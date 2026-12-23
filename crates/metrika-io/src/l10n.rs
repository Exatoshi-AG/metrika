//! Labels for Word/Excel exports and commercial conditions, in the language of the document.

/// Translate a fixed Italian label; unknown labels (user data) are returned unchanged.
pub fn label<'a>(it: &'a str, lang: &str) -> &'a str {
    let (de, fr, en) = match it {
        "Progetto" => ("Projekt", "Projet", "Project"),
        "Ricapitolazione" => ("Zusammenstellung", "Récapitulation", "Summary"),
        "Capitolo" => ("Kapitel", "Chapitre", "Chapter"),
        "Posizione" => ("Position", "Position", "Item"),
        "Descrizione" => ("Beschreibung", "Description", "Description"),
        "Pos." => ("Pos.", "Pos.", "Item"),
        "Un." => ("ME", "Un.", "Unit"),
        "Quantità" => ("Menge", "Quantité", "Quantity"),
        "Prezzo" => ("Preis", "Prix", "Price"),
        "Importo" => ("Betrag", "Montant", "Amount"),
        "Prezzo CHF" => ("Preis CHF", "Prix CHF", "Price CHF"),
        "Importo CHF" => ("Betrag CHF", "Montant CHF", "Amount CHF"),
        "Totale netto" => ("Nettototal", "Total net", "Net total"),
        "IMPORTO LORDO (CHF)" => ("BRUTTOBETRAG (CHF)", "MONTANT BRUT (CHF)", "GROSS AMOUNT (CHF)"),
        "TOTALE NETTO IVA INCL. (CHF)" => (
            "NETTOTOTAL INKL. MWST. (CHF)",
            "TOTAL NET TVA INCL. (CHF)",
            "NET TOTAL INCL. VAT (CHF)",
        ),
        "Computo" => ("Ausmass", "Métré", "Measurement"),
        "Importo lordo" => ("Bruttobetrag", "Montant brut", "Gross amount"),
        "Ribasso" => ("Rabatt", "Rabais", "Discount"),
        "Totale parziale" => ("Zwischentotal", "Sous-total", "Subtotal"),
        "Sconto" => ("Skonto", "Escompte", "Cash discount"),
        "Trattenuta di garanzia" => ("Rückbehalt", "Retenue de garantie", "Retention"),
        "Deduzione acconti / situazioni prec." => (
            "Abzug Akonto / bisherige Teilrechnungen",
            "Déduction acomptes / situations préc.",
            "Deduction of advances / previous claims",
        ),
        "Totale IVA esclusa" => ("Total exkl. MwSt.", "Total hors TVA", "Total excl. VAT"),
        "IVA" => ("MwSt.", "TVA", "VAT"),
        _ => return it,
    };
    match lang {
        "de" => de,
        "fr" => fr,
        "en" => en,
        _ => it,
    }
}

#[cfg(test)]
mod tests {
    use super::label;

    #[test]
    fn translates_fixed_labels_and_keeps_user_text() {
        assert_eq!(label("Quantità", "de"), "Menge");
        assert_eq!(label("Totale netto", "fr"), "Total net");
        assert_eq!(label("IVA", "en"), "VAT");
        assert_eq!(label("Quantità", "it"), "Quantità");
        assert_eq!(label("Scavo generale", "de"), "Scavo generale");
    }
}
