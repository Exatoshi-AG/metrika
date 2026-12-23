pub mod accounting;
pub mod compare;
pub mod crbx;
pub mod docx;
pub mod gaeb;
pub mod l10n;
pub mod pdf;
pub mod qrbill;
pub mod sia451;
pub mod xlsx;

pub use accounting::*;
pub use compare::*;
pub use crbx::*;
pub use docx::*;
pub use gaeb::*;
pub use pdf::*;
pub use qrbill::*;
pub use sia451::*;
pub use xlsx::*;

/// Build a canonical SIA 451 / IfA18 document struct from an `ExportDocInput`.
pub fn export_input_to_sia451(input: &ExportDocInput<'_>, generator: &str) -> Sia451Document {
    Sia451Document {
        raw_header: String::new(),
        project_name: format!("{}-{}", input.project.number, input.project.name),
        document_number: input.document.number.clone(),
        title: input.document.title.clone(),
        generator: generator.to_string(),
        language: input.document.language.clone(),
        conditions: input
            .conditions
            .iter()
            .map(|c| Sia451Condition {
                level: c.level,
                name: c.name.clone(),
                is_percentage: c.is_percentage,
                rate_or_amount: if c.is_percentage {
                    c.percentage
                } else {
                    c.computed_amount
                },
            })
            .collect(),
        chapters: input
            .chapters
            .iter()
            .map(|ch| Sia451Chapter {
                code: ch.code.clone(),
                edition_short: format!("{:02}", ch.edition_year % 100),
                name: ch.name.clone(),
            })
            .collect(),
        positions: input
            .positions
            .iter()
            .map(|p| Sia451Position {
                chapter_code: p.chapter_code.clone(),
                pos_number: p.pos_number.clone(),
                description_lines: p.description.lines().map(String::from).collect(),
                unit: p.unit.clone(),
                unit_price: p.unit_price,
                quantity: p.quantity,
                price_type: Some(p.price_type.clone()),
                quantity_type: Some(p.quantity_type.clone()),
                formulas: input
                    .measurements
                    .iter()
                    .filter(|m| m.position_id == p.id)
                    .map(|m| m.formula.clone())
                    .collect(),
                ..Default::default()
            })
            .collect(),
        sender: "Exatoshi AG / Metrika".into(),
    }
}
