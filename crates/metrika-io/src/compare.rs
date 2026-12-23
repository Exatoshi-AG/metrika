use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::sia451::Sia451Document;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BidderOffer {
    pub bidder_name: String,
    pub doc: Sia451Document,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionComparisonRow {
    pub chapter_code: String,
    pub pos_number: String,
    pub description: String,
    pub unit: Option<String>,
    pub quantity: Decimal,
    pub bidder_prices: BTreeMap<String, Decimal>,
    pub bidder_amounts: BTreeMap<String, Decimal>,
    pub avg_unit_price: Decimal,
    pub min_bidder: Option<String>,
    pub max_bidder: Option<String>,
    pub anomalies: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfferComparisonReport {
    pub bidders: Vec<String>,
    pub bidder_totals: BTreeMap<String, Decimal>,
    pub lowest_bidder: Option<String>,
    pub rows: Vec<PositionComparisonRow>,
    pub anomaly_count: usize,
}

/// Multi-bidder Swiss tender comparison ("Specchietto / Preisvergleich") with +-25% AI anomaly flagging.
pub fn compare_offers(offers: &[BidderOffer], anomaly_threshold_pct: Decimal) -> OfferComparisonReport {
    let bidders: Vec<String> = offers.iter().map(|o| o.bidder_name.clone()).collect();
    let mut bidder_totals: BTreeMap<String, Decimal> = bidders.iter().map(|b| (b.clone(), dec!(0))).collect();
    let mut grouped: BTreeMap<(String, String), PositionComparisonRow> = BTreeMap::new();

    for offer in offers {
        for pos in &offer.doc.positions {
            if pos.unit.is_none() {
                continue;
            }
            let key = (pos.chapter_code.clone(), pos.pos_number.clone());
            let row = grouped.entry(key).or_insert_with(|| PositionComparisonRow {
                chapter_code: pos.chapter_code.clone(),
                pos_number: pos.pos_number.clone(),
                description: pos.description_lines.join(" "),
                unit: pos.unit.clone(),
                quantity: pos.quantity,
                bidder_prices: BTreeMap::new(),
                bidder_amounts: BTreeMap::new(),
                avg_unit_price: dec!(0),
                min_bidder: None,
                max_bidder: None,
                anomalies: Vec::new(),
            });
            let amt = (pos.quantity * pos.unit_price).round_dp(2);
            row.bidder_prices.insert(offer.bidder_name.clone(), pos.unit_price);
            row.bidder_amounts.insert(offer.bidder_name.clone(), amt);
            *bidder_totals.entry(offer.bidder_name.clone()).or_insert(dec!(0)) += amt;
        }
    }

    let mut anomaly_count = 0usize;
    let mut rows = Vec::with_capacity(grouped.len());
    for (_, mut row) in grouped {
        let priced: Vec<(&String, &Decimal)> = row
            .bidder_prices
            .iter()
            .filter(|(_, p)| **p > Decimal::ZERO)
            .collect();
        if !priced.is_empty() {
            let sum: Decimal = priced.iter().map(|(_, p)| **p).sum();
            let avg = (sum / Decimal::from(priced.len() as i64)).round_dp(2);
            row.avg_unit_price = avg;
            row.min_bidder = priced.iter().min_by_key(|(_, p)| **p).map(|(b, _)| (*b).clone());
            row.max_bidder = priced.iter().max_by_key(|(_, p)| **p).map(|(b, _)| (*b).clone());
            if priced.len() >= 2 && avg > Decimal::ZERO {
                for (b, p) in &priced {
                    let delta_pct = ((**p - avg).abs() * dec!(100) / avg).round_dp(1);
                    if delta_pct >= anomaly_threshold_pct {
                        let dir = if **p > avg { "+" } else { "-" };
                        row.anomalies.push(format!("{b}: CHF {} ({dir}{delta_pct}% vs avg {avg})", **p));
                        anomaly_count += 1;
                    }
                }
            }
        }
        rows.push(row);
    }

    let lowest_bidder = bidder_totals
        .iter()
        .filter(|(_, t)| **t > Decimal::ZERO)
        .min_by_key(|(_, t)| **t)
        .map(|(b, _)| b.clone());

    OfferComparisonReport {
        bidders,
        bidder_totals,
        lowest_bidder,
        rows,
        anomaly_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sia451::Sia451Position;

    fn make_offer(name: &str, price: Decimal) -> BidderOffer {
        BidderOffer {
            bidder_name: name.into(),
            doc: Sia451Document {
                raw_header: String::new(),
                project_name: "Test".into(),
                document_number: "001".into(),
                title: "Offer".into(),
                generator: "Test".into(),
                language: "it".into(),
                conditions: vec![],
                chapters: vec![],
                positions: vec![Sia451Position {
                    chapter_code: "113".into(),
                    pos_number: "111.101".into(),
                    description_lines: vec!["Recinzione".into()],
                    unit: Some("m".into()),
                    unit_price: price,
                    quantity: dec!(100),
                    formulas: vec![],
                    ..Default::default()
                }],
                sender: name.into(),
            },
        }
    }

    #[test]
    fn compare_detects_lowest_bidder_and_anomalies() {
        let rep = compare_offers(
            &[
                make_offer("Impresa A", dec!(50)),
                make_offer("Impresa B", dec!(55)),
                make_offer("Impresa C", dec!(120)),
            ],
            dec!(25),
        );
        assert_eq!(rep.lowest_bidder.as_deref(), Some("Impresa A"));
        assert!(rep.anomaly_count >= 1);
    }
}
