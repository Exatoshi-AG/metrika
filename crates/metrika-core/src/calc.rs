use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};

use crate::model::{ConditionLine, DocumentPosition};

/// Swiss tiered rounding rule:
/// <= 5.00 -> 0.05 | <= 50.00 -> 0.10 | <= 100.00 -> 0.50 | > 100.00 -> 1.00
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoundingTier {
    pub up_to: Decimal,
    pub step: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoundingTable {
    pub tiers: Vec<RoundingTier>,
}

impl RoundingTable {
    pub fn swiss_unit_price_default() -> Self {
        Self {
            tiers: vec![
                RoundingTier { up_to: dec!(5.00), step: dec!(0.05) },
                RoundingTier { up_to: dec!(50.00), step: dec!(0.10) },
                RoundingTier { up_to: dec!(100.00), step: dec!(0.50) },
                RoundingTier { up_to: dec!(9999999999.99), step: dec!(1.00) },
            ],
        }
    }

    pub fn round(&self, value: Decimal) -> Decimal {
        let abs = value.abs();
        for tier in &self.tiers {
            if abs <= tier.up_to && tier.step > Decimal::ZERO {
                return round_to_step(value, tier.step);
            }
        }
        round_5_rappen(value)
    }
}

/// Round to any positive step (e.g., 0.05 for Swiss 5-Rappen rounding).
pub fn round_to_step(value: Decimal, step: Decimal) -> Decimal {
    if step <= Decimal::ZERO {
        return value.round_dp(2);
    }
    let scaled = (value / step).round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    (scaled * step).round_dp(2)
}

/// Standard Swiss 5-Rappen rounding (0.05 CHF).
pub fn round_5_rappen(value: Decimal) -> Decimal {
    round_to_step(value, dec!(0.05))
}

/// 4-Element Swiss analytical unit price calculation (`Kalkulation`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceAnalysisInput {
    pub salary_hours: Decimal,
    pub salary_rate_chf: Decimal,
    pub salary_supplement_pct: Decimal,
    pub material_cost_chf: Decimal,
    pub material_supplement_pct: Decimal,
    pub inventory_cost_chf: Decimal,
    pub inventory_supplement_pct: Decimal,
    pub subcontractor_cost_chf: Decimal,
    pub subcontractor_supplement_pct: Decimal,
    pub risk_profit_pct: Decimal,
    pub apply_swiss_rounding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceAnalysisResult {
    pub salary_total: Decimal,
    pub material_total: Decimal,
    pub inventory_total: Decimal,
    pub subcontractor_total: Decimal,
    pub net_cost: Decimal,
    pub unit_price_raw: Decimal,
    pub unit_price_final: Decimal,
}

pub fn calculate_price_analysis(
    input: &PriceAnalysisInput,
    rounding: &RoundingTable,
) -> PriceAnalysisResult {
    let hundred = dec!(100);
    let salary_base = input.salary_hours * input.salary_rate_chf;
    let salary_total = (salary_base * (Decimal::ONE + input.salary_supplement_pct / hundred)).round_dp(2);
    let material_total = (input.material_cost_chf * (Decimal::ONE + input.material_supplement_pct / hundred)).round_dp(2);
    let inventory_total = (input.inventory_cost_chf * (Decimal::ONE + input.inventory_supplement_pct / hundred)).round_dp(2);
    let subcontractor_total = (input.subcontractor_cost_chf * (Decimal::ONE + input.subcontractor_supplement_pct / hundred)).round_dp(2);

    let net_cost = salary_total + material_total + inventory_total + subcontractor_total;
    let unit_price_raw = (net_cost * (Decimal::ONE + input.risk_profit_pct / hundred)).round_dp(2);
    let unit_price_final = if input.apply_swiss_rounding {
        rounding.round(unit_price_raw)
    } else {
        unit_price_raw
    };

    PriceAnalysisResult {
        salary_total,
        material_total,
        inventory_total,
        subcontractor_total,
        net_cost,
        unit_price_raw,
        unit_price_final,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentTotals {
    pub gross_total: Decimal,
    pub net_without_vat: Decimal,
    pub vat_total: Decimal,
    pub net_total: Decimal,
    pub conditions: Vec<ConditionLine>,
}

/// Check if a SIA 451 QuantityType is excluded from the document gross total.
pub fn is_qty_type_excluded(qt: &str) -> bool {
    matches!(qt.trim().to_uppercase().as_str(), "Q" | "R" | "S" | "U")
}

/// Check if a SIA 451 PriceType forces a zero line amount (Incluso / Gratuito / Non offerto).
pub fn is_price_type_zero(pt: &str) -> bool {
    matches!(pt.trim().to_uppercase().as_str(), "I" | "K" | "N")
}

/// Recalculate line amounts and full Swiss commercial conditions cascade.
/// Respects SIA 451 `PriceType` (`I`/`K`/`N` -> 0), `QuantityType` (`Q`/`R`/`S`/`U` -> excluded),
/// `is_alternative`, `retention` (Garantierückbehalt), `advance_deduction` (ACO), and 5-Rappen VAT rounding.
pub fn calculate_document_totals(
    positions: &mut [DocumentPosition],
    mut conditions: Vec<ConditionLine>,
) -> DocumentTotals {
    let mut gross = Decimal::ZERO;
    for p in positions.iter_mut() {
        let is_priced = matches!(
            p.line_type.as_str(),
            "cpn" | "reserve_r" | "free" | "regie" | "open_catalog"
        );
        if !is_priced || is_price_type_zero(&p.price_type) {
            p.amount = Decimal::ZERO;
            continue;
        }
        let amt = (p.quantity * p.unit_price).round_dp(2);
        p.amount = amt;
        let excluded = p.is_alternative || is_qty_type_excluded(&p.quantity_type);
        if !excluded {
            gross += amt;
        }
    }
    gross = gross.round_dp(2);

    conditions.sort_by_key(|c| c.level);
    let mut running = gross;
    let mut level_totals: std::collections::HashMap<i32, Decimal> = std::collections::HashMap::new();
    level_totals.insert(0, gross);

    let mut net_without_vat = gross;
    let mut vat_total = Decimal::ZERO;

    for c in conditions.iter_mut() {
        let base = *level_totals.get(&c.reference_level).unwrap_or(&running);
        match c.category.as_str() {
            "gross" => {
                c.computed_amount = gross;
                c.subtotal_after = gross;
                running = gross;
            }
            "subtotal" => {
                c.computed_amount = Decimal::ZERO;
                c.subtotal_after = running;
            }
            "vat" => {
                net_without_vat = running;
                let vat_amt = if c.is_percentage {
                    round_5_rappen(base * c.percentage / dec!(100))
                } else {
                    c.fixed_amount.round_dp(2)
                };
                c.computed_amount = vat_amt;
                if c.include_in_total {
                    vat_total += vat_amt;
                    running = round_5_rappen(running + vat_amt);
                }
                c.subtotal_after = running;
            }
            _ => {
                // discount / cash_discount / retention / advance_deduction / misc
                let raw = if c.is_percentage {
                    (base * c.percentage / dec!(100)).round_dp(2)
                } else {
                    c.fixed_amount.round_dp(2)
                };
                let signed = if c.operand == "-" { -raw.abs() } else { raw.abs() };
                c.computed_amount = signed;
                if c.include_in_total {
                    running = (running + signed).round_dp(2);
                }
                c.subtotal_after = running;
            }
        }
        level_totals.insert(c.level, c.subtotal_after);
    }

    if vat_total == Decimal::ZERO {
        net_without_vat = running;
    }
    let net_total = round_5_rappen(running);

    DocumentTotals {
        gross_total: gross,
        net_without_vat,
        vat_total,
        net_total,
        conditions,
    }
}

/// Full Swiss SIA 118 condition cascade:
/// 0 Gross -> 1 Ribasso -> 2 Totale parziale -> 3 Sconto -> 4 Trattenuta garanzia (SIA 118)
/// -> 5 Deduzione acconti/situazioni prec. (ACO) -> 6 Totale IVA esclusa -> 7 IVA (8.1%)
pub fn default_swiss_conditions(document_id: i64, vat_pct: Decimal) -> Vec<ConditionLine> {
    vec![
        ConditionLine {
            id: 0, document_id, level: 0, reference_level: 0,
            category: "gross".into(), name: "Importo lordo".into(), operand: "+".into(),
            is_percentage: false, percentage: dec!(0), fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: None, include_in_total: true,
        },
        ConditionLine {
            id: 0, document_id, level: 1, reference_level: 0,
            category: "discount".into(), name: "Ribasso".into(), operand: "-".into(),
            is_percentage: true, percentage: dec!(0), fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: None, include_in_total: true,
        },
        ConditionLine {
            id: 0, document_id, level: 2, reference_level: 1,
            category: "subtotal".into(), name: "Totale parziale".into(), operand: "+".into(),
            is_percentage: false, percentage: dec!(0), fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: None, include_in_total: true,
        },
        ConditionLine {
            id: 0, document_id, level: 3, reference_level: 2,
            category: "cash_discount".into(), name: "Sconto".into(), operand: "-".into(),
            is_percentage: true, percentage: dec!(0), fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: None, include_in_total: true,
        },
        ConditionLine {
            id: 0, document_id, level: 4, reference_level: 3,
            category: "retention".into(), name: "Trattenuta di garanzia".into(), operand: "-".into(),
            is_percentage: true, percentage: dec!(0), fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: None, include_in_total: true,
        },
        ConditionLine {
            id: 0, document_id, level: 5, reference_level: 4,
            category: "advance_deduction".into(), name: "Deduzione acconti / situazioni prec.".into(), operand: "-".into(),
            is_percentage: false, percentage: dec!(0), fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: None, include_in_total: true,
        },
        ConditionLine {
            id: 0, document_id, level: 6, reference_level: 5,
            category: "subtotal".into(), name: "Totale IVA esclusa".into(), operand: "+".into(),
            is_percentage: false, percentage: dec!(0), fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: None, include_in_total: true,
        },
        ConditionLine {
            id: 0, document_id, level: 7, reference_level: 6,
            category: "vat".into(), name: "IVA".into(), operand: "+".into(),
            is_percentage: true, percentage: vat_pct, fixed_amount: dec!(0),
            computed_amount: dec!(0), subtotal_after: dec!(0), vat_code: Some("1".into()), include_in_total: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pos(id: i64, qty: Decimal, price: Decimal, is_alt: bool, pt: &str, qt: &str) -> DocumentPosition {
        DocumentPosition {
            id, document_id: 1, chapter_id: None, chapter_code: "113".into(),
            pos_number: "121.101".into(), line_type: "cpn".into(),
            is_reserve: false, is_alternative: is_alt, variant_group: None,
            description: "Voce demo".into(), unit: Some("m".into()),
            quantity: qty, quantity_measured: qty,
            unit_price: price, amount: dec!(0), vat_code: "1".into(),
            bkp_code: Some("211".into()), eccc_code: None, ecodevis_code: None,
            price_type: pt.into(), quantity_type: qt.into(),
            quantity_contract: qty, quantity_previous: dec!(0), remark: None,
            sort_order: id,
        }
    }

    #[test]
    fn test_swiss_rappenrundung() {
        assert_eq!(round_5_rappen(dec!(10.02)), dec!(10.00));
        assert_eq!(round_5_rappen(dec!(10.03)), dec!(10.05));
        assert_eq!(round_5_rappen(dec!(10.075)), dec!(10.10));
        let tbl = RoundingTable::swiss_unit_price_default();
        assert_eq!(tbl.round(dec!(4.13)), dec!(4.15));
        assert_eq!(tbl.round(dec!(32.14)), dec!(32.10));
        assert_eq!(tbl.round(dec!(74.30)), dec!(74.50));
        assert_eq!(tbl.round(dec!(248.60)), dec!(249.00));
    }

    #[test]
    fn test_swiss_conditions_cascade_vat_8_1() {
        let mut positions = vec![
            sample_pos(1, dec!(206), dec!(50.00), false, "A", "A"),
            sample_pos(2, dec!(100), dec!(99.00), true, "A", "A"),  // alternative -> excluded
            sample_pos(3, dec!(10), dec!(80.00), false, "I", "A"),  // Incluso -> 0
            sample_pos(4, dec!(10), dec!(80.00), false, "A", "Q"),  // Eventuale esclusa -> excluded
        ];
        let mut conds = default_swiss_conditions(1, dec!(8.1));
        conds[1].percentage = dec!(5.0); // 5% Ribasso
        conds[3].percentage = dec!(2.0); // 2% Sconto
        let res = calculate_document_totals(&mut positions, conds);
        assert_eq!(res.gross_total, dec!(10300.00));
        assert_eq!(res.net_without_vat, dec!(9589.30));
        assert_eq!(res.vat_total, dec!(776.75));
        assert_eq!(res.net_total, dec!(10366.05));
    }

    #[test]
    fn test_situation_retention_and_advance_deduction() {
        let mut positions = vec![sample_pos(1, dec!(100), dec!(1000.00), false, "A", "A")];
        let mut conds = default_swiss_conditions(1, dec!(8.1));
        conds[4].percentage = dec!(10.0); // 10% Garanzia SIA 118 = -10'000
        conds[5].fixed_amount = dec!(30000.00); // Acconto precedente = -30'000
        let res = calculate_document_totals(&mut positions, conds);
        // Gross 100'000 -> -10'000 garanzia -> 90'000 -> -30'000 acconto -> 60'000 imponibile
        // IVA 8.1% di 60'000 = 4'860.00 -> Net payable 64'860.00
        assert_eq!(res.gross_total, dec!(100000.00));
        assert_eq!(res.net_without_vat, dec!(60000.00));
        assert_eq!(res.vat_total, dec!(4860.00));
        assert_eq!(res.net_total, dec!(64860.00));
    }
}
