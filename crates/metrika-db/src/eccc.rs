//! Swiss SN 506 511 (`eCCC-E` / `eBKP-H`) and SN 506 512 (`eCCC-GC` / `eBKP-T`)
//! element-based construction cost classification, quadrilingual lookup,
//! deterministic BKP/MTK -> eCCC auto-mapping, and exact decimal cost aggregation.

use anyhow::{anyhow, Result};
use metrika_core::{DocumentPosition, EcccEntry, EcccSummaryReport, EcccSummaryRow};
use rusqlite::{params, Connection};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::collections::BTreeMap;
use std::str::FromStr;

use crate::repo::MetrikaDb;

pub const STD_ECCC_E: &str = "eCCC-E";
pub const STD_ECCC_GC: &str = "eCCC-GC";

struct SeedRow {
    standard: &'static str,
    code: &'static str,
    level: i32,
    parent: Option<&'static str>,
    it: &'static str,
    de: &'static str,
    fr: &'static str,
    en: &'static str,
    unit: Option<&'static str>,
    bkp: Option<&'static str>,
}

macro_rules! e {
    ($std:expr, $code:expr, $lvl:expr, $par:expr, $it:expr, $de:expr, $fr:expr, $en:expr, $u:expr, $bkp:expr) => {
        SeedRow {
            standard: $std,
            code: $code,
            level: $lvl,
            parent: $par,
            it: $it,
            de: $de,
            fr: $fr,
            en: $en,
            unit: $u,
            bkp: $bkp,
        }
    };
}

/// Clean-room canonical SN 506 511 (eCCC-E / eBKP-H) & SN 506 512 (eCCC-GC / eBKP-T)
/// main groups, element groups and key sub-elements in IT / DE / FR / EN.
const ECCC_SEED: &[SeedRow] = &[
    // ==================== SN 506 511 — eCCC-E / eBKP-H (Edilizia) ====================
    e!(STD_ECCC_E, "A", 1, None, "Terreno", "Grundstück", "Terrain", "Land & Site", Some("m²"), Some("0")),
    e!(STD_ECCC_E, "A1", 2, Some("A"), "Acquisizione terreno", "Grundstückserwerb", "Acquisition du terrain", "Land acquisition", Some("m²"), Some("01")),
    e!(STD_ECCC_E, "A2", 2, Some("A"), "Diritti di superficie e servitù", "Baurechte und Dienstbarkeiten", "Droits de superficie et servitudes", "Building rights & easements", Some("gl"), Some("02")),

    e!(STD_ECCC_E, "B", 1, None, "Preparazione", "Vorbereitung", "Travaux préparatoires", "Site Preparation", Some("m²"), Some("1")),
    e!(STD_ECCC_E, "B1", 2, Some("B"), "Rilievi, sondaggi e perizie", "Bestandsaufnahmen und Untersuchungen", "Relevés, sondages et expertises", "Surveys, soil tests & audits", Some("gl"), Some("10")),
    e!(STD_ECCC_E, "B2", 2, Some("B"), "Impianto di cantiere e ponteggi", "Baustelleneinrichtung und Gerüste", "Installation de chantier et échafaudages", "Site setup & scaffolding", Some("gl"), Some("111")),
    e!(STD_ECCC_E, "B3", 2, Some("B"), "Demolizioni, smontaggi e bonifiche", "Abbruch, Rückbau und Schadstoffsanierung", "Démolitions, déposes et désamiantage", "Demolition, strip-out & hazmat", Some("m³"), Some("112")),
    e!(STD_ECCC_E, "B4", 2, Some("B"), "Messa in sicurezza e sottomurazioni", "Sicherungen und Unterfangungen", "Sécurisations et reprises en sous-œuvre", "Shoring & underpinning", Some("m²"), Some("12")),
    e!(STD_ECCC_E, "B5", 2, Some("B"), "Fossa di scavo e movimenti di terra", "Baugrube und Erdarbeiten", "Fouille et terrassements", "Excavation pit & earthworks", Some("m³"), Some("201")),
    e!(STD_ECCC_E, "B6", 2, Some("B"), "Fondazioni speciali (pali, paratie, tiranti)", "Spezialtiefbau (Pfähle, Baugrubenabschluss)", "Fondations spéciales (pieux, parois, tirants)", "Deep foundations & piling", Some("m"), Some("201")),
    e!(STD_ECCC_E, "B7", 2, Some("B"), "Condotte di allacciamento e canalizzazioni", "Werkleitungen und Erschliessung", "Conduites de raccordement et réseaux", "Site utilities & connections", Some("m"), Some("151")),

    e!(STD_ECCC_E, "C", 1, None, "Costruzione dell’edificio", "Konstruktion Gebäude", "Gros œuvre du bâtiment", "Building Structure", Some("m²"), Some("21")),
    e!(STD_ECCC_E, "C1", 2, Some("C"), "Fondazioni e platee", "Bodenplatte und Fundamente", "Fondations et radiers", "Foundations & raft slabs", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "C2", 2, Some("C"), "Pareti portanti e non portanti grezze", "Wandkonstruktion", "Murs porteurs et gros œuvre", "Structural & core walls", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "C2.1", 3, Some("C2"), "Pareti esterne (calcestruzzo, muratura, legno)", "Aussenwandkonstruktion", "Murs extérieurs porteurs", "External structural walls", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "C2.2", 3, Some("C2"), "Pareti interne portanti e vani scala", "Innenwandkonstruktion", "Murs intérieurs porteurs et noyaux", "Internal structural walls & cores", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "C3", 2, Some("C"), "Pilastri e sostegni", "Stützenkonstruktion", "Poteaux et colonnes", "Columns & piers", Some("pz"), Some("211")),
    e!(STD_ECCC_E, "C4", 2, Some("C"), "Solette, travi, scale e tetto portante", "Decken- und Dachkonstruktion", "Dalles, poutres, escaliers et charpente", "Slabs, beams, stairs & roof frame", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "C4.1", 3, Some("C4"), "Solette e travi (c.a., prefabbricati, legno/CLT)", "Decken und Unterzüge", "Dalles et poutres (béton, CLT)", "Floor slabs & beams", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "C4.2", 3, Some("C4"), "Scale e rampe strutturali", "Treppen- und Rampenkonstruktion", "Escaliers et rampes structurels", "Structural stairs & ramps", Some("pz"), Some("211")),
    e!(STD_ECCC_E, "C4.3", 3, Some("C4"), "Balconi e logge a sbalzo", "Balkon- und Kragplatten", "Balcons et dalles en porte-à-faux", "Balconies & cantilevers", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "C4.4", 3, Some("C4"), "Struttura portante copertura (legno / acciaio)", "Dachkonstruktion (Holzbau / Stahlbau)", "Charpente toiture (bois / acier)", "Roof structural frame (timber/steel)", Some("m²"), Some("214")),

    e!(STD_ECCC_E, "D", 1, None, "Impianti tecnici", "Technik", "Installations techniques", "Building Services (MEP)", Some("m²"), Some("23")),
    e!(STD_ECCC_E, "D1", 2, Some("D"), "Impianti elettrici e fotovoltaico", "Elektroanlagen und Photovoltaik", "Installations électriques et PV", "Electrical & solar PV systems", Some("m²"), Some("232")),
    e!(STD_ECCC_E, "D1.1", 3, Some("D1"), "Corrente forte, quadri e illuminazione", "Starkstrom, Verteilungen und Beleuchtung", "Courant fort, tableaux et éclairage", "Strong current, switchgear & lighting", Some("m²"), Some("232")),
    e!(STD_ECCC_E, "D1.2", 3, Some("D1"), "Corrente debole, IT, fibra e sicurezza", "Schwachstrom, IT, LWL und Sicherheit", "Courant faible, IT, fibre et sécurité", "Low voltage, IT, fibre & security", Some("m²"), Some("236")),
    e!(STD_ECCC_E, "D1.3", 3, Some("D1"), "Fotovoltaico, accumulo e ricarica EV", "Photovoltaik, Speicher und E-Mobilität", "Photovoltaïque, batteries et bornes VE", "Solar PV, battery storage & EV", Some("pz"), Some("232")),
    e!(STD_ECCC_E, "D2", 2, Some("D"), "Automazione edifici (KNX / MCR / BMS)", "Gebäudeautomation (KNX / MSRL / BMS)", "Automation bâtiment (KNX / MCR / GTB)", "Building automation (KNX/BMS)", Some("m²"), Some("237")),
    e!(STD_ECCC_E, "D3", 2, Some("D"), "Impianti di sicurezza e antincendio (VKF)", "Brandschutz- und Sicherheitsanlagen (VKF)", "Détection incendie et sprinklers (AEAI)", "Fire detection & sprinkler systems", Some("m²"), Some("254")),
    e!(STD_ECCC_E, "D5", 2, Some("D"), "Impianti di riscaldamento e produzione calore", "Wärmeanlagen und Heizung", "Installations de chauffage", "Heating & heat generation", Some("m²"), Some("242")),
    e!(STD_ECCC_E, "D5.1", 3, Some("D5"), "Produzione calore (PdC, geotermia, telerisc.)", "Wärmeerzeugung (WP, Erdsonde, Fernwärme)", "Production chaleur (PAC, géothermie, CAD)", "Heat plant (heat pump, geo, district)", Some("pz"), Some("242")),
    e!(STD_ECCC_E, "D5.2", 3, Some("D5"), "Distribuzione calore, serpentine e radiatori", "Wärmeverteilung, Bodenheizung, Heizkörper", "Distribution chaleur, sol et radiateurs", "Heat distribution, UFH & emitters", Some("m²"), Some("242")),
    e!(STD_ECCC_E, "D6", 2, Some("D"), "Impianti di ventilazione e climatizzazione", "Lufttechnische Anlagen (KWL / Klima)", "Ventilation mécanique et climatisation", "Ventilation, MVHR & cooling", Some("m²"), Some("244")),
    e!(STD_ECCC_E, "D7", 2, Some("D"), "Impianti sanitari", "Wasseranlagen / Sanitär", "Installations sanitaires", "Plumbing & sanitary systems", Some("pz"), Some("251")),
    e!(STD_ECCC_E, "D7.1", 3, Some("D7"), "Condotte adduzione, scarichi e isolamento", "Versorgungs- und Entsorgungsleitungen", "Conduites alimentation et évacuations", "Supply & drainage pipework", Some("m"), Some("251")),
    e!(STD_ECCC_E, "D7.2", 3, Some("D7"), "Apparecchi sanitari, rubinetteria e trattamento", "Sanitärapparate und Armaturen", "Appareils sanitaires et robinetterie", "Sanitary fixtures & brassware", Some("pz"), Some("251")),
    e!(STD_ECCC_E, "D8", 2, Some("D"), "Impianti di trasporto (ascensori, scale mobili)", "Transportanlagen (Aufzüge, Fahrtreppen)", "Transports verticaux (ascenseurs, escalators)", "Vertical transport (lifts & escalators)", Some("pz"), Some("261")),

    e!(STD_ECCC_E, "E", 1, None, "Rivestimento esterno dell’edificio", "Äussere Wandbekleidung Gebäude", "Enveloppe et revêtements extérieurs", "External Envelope & Facades", Some("m²"), Some("22")),
    e!(STD_ECCC_E, "E1", 2, Some("E"), "Rivestimenti pareti esterne interrate (SIA 272)", "Äussere Wandbekleidung unter Terrain (SIA 272)", "Étanchéités et isolations enterrées (SIA 272)", "Below-grade tanking & insulation", Some("m²"), Some("211")),
    e!(STD_ECCC_E, "E2", 2, Some("E"), "Rivestimenti facciate fuori terra", "Äussere Wandbekleidung über Terrain", "Revêtements de façades hors sol", "Above-grade facade cladding", Some("m²"), Some("226")),
    e!(STD_ECCC_E, "E2.1", 3, Some("E2"), "Isolamento a cappotto ETICS e intonaci esterni", "Verputzte Aussenwärmedämmung (VAWD)", "Isolation thermique extérieure (ITE) et crépis", "ETICS thermal cladding & render", Some("m²"), Some("226")),
    e!(STD_ECCC_E, "E2.2", 3, Some("E2"), "Facciate ventilate e rivestimenti in pietra/legno", "Hinterlüftete Fassadenbekleidungen", "Façades ventilées, pierre et bois", "Ventilated rainscreen facades", Some("m²"), Some("226")),
    e!(STD_ECCC_E, "E2.3", 3, Some("E2"), "Facciate strutturali vetro-metallo (Curtain Wall)", "Pfosten-Riegel- und Glasfassaden", "Façades rideaux verre-métal", "Glazed stick/unitized curtain walls", Some("m²"), Some("221")),
    e!(STD_ECCC_E, "E3", 2, Some("E"), "Finestre, porte esterne e protezione solare", "Fenster, Aussentüren und Sonnenschutz", "Fenêtres, portes extérieures et stores", "Windows, external doors & shading", Some("m²"), Some("221")),
    e!(STD_ECCC_E, "E3.1", 3, Some("E3"), "Finestre e vetrate isolanti (SIA 331)", "Fenster und Verglasungen (SIA 331)", "Fenêtres et vitrages isolants (SIA 331)", "Insulated windows & glazing (SIA 331)", Some("m²"), Some("221")),
    e!(STD_ECCC_E, "E3.2", 3, Some("E3"), "Porte esterne, portoni garage e chiusure", "Aussentüren, Garagen- und Industrietore", "Portes extérieures, garages et portails", "External doors & sectional gates", Some("pz"), Some("221")),
    e!(STD_ECCC_E, "E3.3", 3, Some("E3"), "Protezione solare, lamelle, tende e pergole", "Sonnen- und Wetterschutz, Storen", "Protection solaire, stores et pergolas", "Solar shading, blinds & pergolas", Some("m²"), Some("228")),

    e!(STD_ECCC_E, "F", 1, None, "Copertura dell’edificio", "Bedachung Gebäude", "Toiture du bâtiment", "Roofing & Roof Openings", Some("m²"), Some("224")),
    e!(STD_ECCC_E, "F1", 2, Some("F"), "Manti di copertura, impermeabilizzazioni e lattoneria", "Dachhaut, Abdichtung und Spenglerarbeiten", "Couverture, étanchéité et ferblanterie", "Roof membranes, tiles & flashings", Some("m²"), Some("224")),
    e!(STD_ECCC_E, "F1.1", 3, Some("F1"), "Tetti piani, impermeabilizzazioni e tetti verdi", "Flachdachabdichtungen und Gründächer", "Toitures plates, étanchéités et toits verts", "Flat-roof tanking & green roofs", Some("m²"), Some("224")),
    e!(STD_ECCC_E, "F1.2", 3, Some("F1"), "Tetti a falda (tegole, lamiera, sottotetti)", "Steildachdeckungen", "Couvertures en pente (tuiles, métal)", "Pitched roof coverings", Some("m²"), Some("224")),
    e!(STD_ECCC_E, "F1.3", 3, Some("F1"), "Opere da lattoniere e parafulmini esterni", "Spenglerarbeiten und äusserer Blitzschutz", "Ferblanterie et paratonnerres", "Sheet-metal flashings & gutters", Some("m"), Some("222")),
    e!(STD_ECCC_E, "F2", 2, Some("F"), "Lucernari, evacuatori fumo EFC e linee vita", "Oblichter, RWA und Dachsicherung (EN 795)", "Lanternaux, EFC et lignes de vie", "Skylights, smoke vents & lifelines", Some("pz"), Some("224")),

    e!(STD_ECCC_E, "G", 1, None, "Finiture dell’edificio", "Ausbau Gebäude", "Aménagements intérieurs", "Interior Fit-Out & Finishes", Some("m²"), Some("27")),
    e!(STD_ECCC_E, "G1", 2, Some("G"), "Pareti divisorie interne, cartongesso e sigillature EI", "Trennwände, Trockenbau und Abschottungen EI", "Cloisons, plâtrerie sèche et coupe-feu EI", "Internal partitions, drywall & firestops", Some("m²"), Some("271")),
    e!(STD_ECCC_E, "G2", 2, Some("G"), "Rivestimenti pavimenti e massetti", "Bodenbeläge und Unterlagsböden", "Chapes et revêtements de sols", "Floor screeds & floor finishes", Some("m²"), Some("281")),
    e!(STD_ECCC_E, "G2.1", 3, Some("G2"), "Massetti (Unterlagsboden) e isolamenti acustici", "Unterlagsböden und Trittschalldämmung", "Chapes flottantes et isolation phonique", "Screeds & impact-sound mats", Some("m²"), Some("281")),
    e!(STD_ECCC_E, "G2.2", 3, Some("G2"), "Parquet, piastrelle, pietra naturale e resine", "Parkett, Platten, Naturstein und Kunstharz", "Parquets, carrelages, pierre et résines", "Parquet, ceramic tiles, stone & resin", Some("m²"), Some("281")),
    e!(STD_ECCC_E, "G2.3", 3, Some("G2"), "Pavimenti sopraelevati, intercapedini e zoccolini", "Doppelböden, Hohlraumböden und Sockelleisten", "Faux-planchers techniques et plinthes", "Raised access floors & skirtings", Some("m²"), Some("281")),
    e!(STD_ECCC_E, "G3", 2, Some("G"), "Rivestimenti pareti interne (intonaci, pitture, piastrelle)", "Wandbekleidungen (Gipser, Maler, Platten)", "Revêtements muraux (crépis, peinture, faïence)", "Wall plaster, paint & wall tiling", Some("m²"), Some("285")),
    e!(STD_ECCC_E, "G4", 2, Some("G"), "Controsoffitti, acustica e finiture soffitti", "Deckenbekleidungen und Raumakustik", "Faux-plafonds et acoustique intérieure", "Suspended ceilings & room acoustics", Some("m²"), Some("271")),
    e!(STD_ECCC_E, "G5", 2, Some("G"), "Porte interne, piani chiavi, fabbro e cucine", "Innentüren, Schliessanlagen, Metallbau, Küchen", "Portes intérieures, clés, serrurerie, cuisines", "Interior doors, locks, metalwork & kitchens", Some("pz"), Some("273")),
    e!(STD_ECCC_E, "G5.1", 3, Some("G5"), "Porte interne, telai e serrature / piani chiavi", "Innentüren und Schliessanlagen", "Portes intérieures et plans de fermeture", "Interior doors & master-key systems", Some("pz"), Some("273")),
    e!(STD_ECCC_E, "G5.2", 3, Some("G5"), "Parapetti, ringhiere e opere da fabbro interne", "Geländer und innere Metallbauarbeiten", "Garde-corps et serrurerie intérieure", "Interior railings & metalwork", Some("m"), Some("272")),
    e!(STD_ECCC_E, "G5.3", 3, Some("G5"), "Cucine, armadi a muro e arredi fissi", "Küchen, Einbauschränke und feste Einbauten", "Cuisines, armoires et agencements fixes", "Kitchens & built-in joinery", Some("pz"), Some("258")),
    e!(STD_ECCC_E, "G6", 2, Some("G"), "Pulizie finali, prosciugamento e regie edili", "Baureinigung, Bautrocknung und Regie", "Nettoyage final, assèchement et régies", "Handover clean, drying & daywork", Some("m²"), Some("287")),

    e!(STD_ECCC_E, "H", 1, None, "Impianti d’esercizio e attrezzature speciali", "Nutzungsspezifische Anlagen", "Installations d’exploitation", "Process & Special Equipment", Some("gl"), Some("3")),
    e!(STD_ECCC_E, "H1", 2, Some("H"), "Impianti produttivi, aria compressa e gas tecnici", "Betriebs- und Druckluftanlagen, Gase", "Installations industrielles et gaz techniques", "Industrial plant, compressed air & gases", Some("gl"), Some("256")),
    e!(STD_ECCC_E, "H2", 2, Some("H"), "Rifugi protezione civile (PCi / TWK)", "Zivilschutz-Schutzräume (BABS / TWK)", "Abris protection civile (PCi / OFPP)", "Civil-defence shelters (BABS/TWK)", Some("pz"), Some("211")),
    e!(STD_ECCC_E, "H3", 2, Some("H"), "Piscine, wellness e sale server dedicate", "Pools, Wellness und Rechenzentren", "Piscines, wellness et salles serveurs", "Pools, wellness & server rooms", Some("gl"), Some("423")),

    e!(STD_ECCC_E, "I", 1, None, "Sistemazioni esterne dell’edificio", "Umgebung Gebäude", "Aménagements extérieurs", "External Works & Landscaping", Some("m²"), Some("4")),
    e!(STD_ECCC_E, "I1", 2, Some("I"), "Modellazione terreno e scavi esterni", "Erdarbeiten Umgebung", "Terrassements extérieurs", "External grading & earthworks", Some("m³"), Some("41")),
    e!(STD_ECCC_E, "I2", 2, Some("I"), "Opere da giardiniere, prati e piantumazioni", "Gartenbau und Begrünung", "Espaces verts et plantations", "Soft landscaping & planting", Some("m²"), Some("422")),
    e!(STD_ECCC_E, "I3", 2, Some("I"), "Pavimentazioni esterne, accessi e posteggi", "Hartflächen, Zufahrten und Parkplätze", "Revêtements extérieurs, accès et parkings", "Hardscaping, paving & driveways", Some("m²"), Some("421")),
    e!(STD_ECCC_E, "I4", 2, Some("I"), "Muri di sostegno, recinzioni e cassette postali", "Stützmauern, Zäune und Briefkästen", "Murs, clôtures et boîtes aux lettres", "Retaining walls, fences & mailboxes", Some("m"), Some("421")),
    e!(STD_ECCC_E, "I5", 2, Some("I"), "Illuminazione esterna, drenaggi e irrigazione", "Aussenbeleuchtung, Entwässerung, Bewässerung", "Éclairage extérieur, drainage et arrosage", "Site lighting, drainage & irrigation", Some("gl"), Some("421")),

    e!(STD_ECCC_E, "V", 1, None, "Costi di progettazione e direzione lavori", "Planungskosten", "Frais d’études et honoraires", "Design & Consultancy Fees", Some("gl"), Some("29")),
    e!(STD_ECCC_E, "V1", 2, Some("V"), "Onorari architetto e direzione lavori (SIA 102)", "Architektur und Bauleitung (SIA 102)", "Honoraires architecte et DT (SIA 102)", "Architect & site management (SIA 102)", Some("gl"), Some("291")),
    e!(STD_ECCC_E, "V2", 2, Some("V"), "Onorari ingegnere civile (SIA 103)", "Bauingenieur (SIA 103)", "Honoraires ingénieur civil (SIA 103)", "Structural engineer (SIA 103)", Some("gl"), Some("292")),
    e!(STD_ECCC_E, "V3", 2, Some("V"), "Onorari ingegneri impiantisti (SIA 108)", "HLKS- und Elektroplaner (SIA 108)", "Honoraires ingénieurs CVSE (SIA 108)", "MEP engineering fees (SIA 108)", Some("gl"), Some("293")),
    e!(STD_ECCC_E, "V4", 2, Some("V"), "Specialisti (CECE, acustica, geologia, BIM 3D)", "Spezialisten (GEAK, Akustik, Geologie, BIM)", "Spécialistes (CECB, acoustique, géologie, BIM)", "Specialists (energy, acoustics, LiDAR/BIM)", Some("gl"), Some("296")),

    e!(STD_ECCC_E, "W", 1, None, "Costi accessori e prove", "Nebenkosten", "Frais secondaires et essais", "Secondary Costs & Permits", Some("gl"), Some("5")),
    e!(STD_ECCC_E, "W1", 2, Some("W"), "Permessi di costruzione, tasse e allacciamenti", "Bewilligungen, Gebühren und Anschlusskosten", "Autorisations, taxes et raccordements", "Building permits & utility fees", Some("gl"), Some("51")),
    e!(STD_ECCC_E, "W2", 2, Some("W"), "Assicurazioni cantiere e costi finanziari", "Bauversicherungen und Finanzierung", "Assurances chantier et financement", "Construction insurance & financing", Some("gl"), Some("53")),
    e!(STD_ECCC_E, "W3", 2, Some("W"), "Prove di laboratorio, collaudi e campioni", "Prüfungen, Abnahmen und Muster", "Essais laboratoire, réceptions et échantillons", "Testing, commissioning & mock-ups", Some("gl"), Some("52")),

    e!(STD_ECCC_E, "Y", 1, None, "Riserve e imprevisti", "Reserve", "Réserves et imprévus", "Contingencies & Reserves", Some("gl"), Some("6")),
    e!(STD_ECCC_E, "Y1", 2, Some("Y"), "Riserve generali di progetto", "Projektreserven / Unvorhergesehenes", "Réserves générales de projet", "Project contingency reserve", Some("gl"), Some("61")),
    e!(STD_ECCC_E, "Z", 1, None, "Imposta sul valore aggiunto (IVA)", "Mehrwertsteuer (MWST)", "Taxe sur la valeur ajoutée (TVA)", "Value Added Tax (VAT)", Some("gl"), Some("9")),
    e!(STD_ECCC_E, "Z1", 2, Some("Z"), "IVA svizzera 8.1%", "Schweizer MWST 8.1%", "TVA suisse 8.1%", "Swiss VAT 8.1%", Some("gl"), Some("91")),

    // ==================== SN 506 512 — eCCC-GC / eBKP-T (Genio civile, gruppi ufficiali L–R + comuni A/B/V/W/Y/Z) ====================
    e!(STD_ECCC_GC, "A", 1, None, "Terreno e diritti (Genio civile)", "Grundstück (Tiefbau)", "Terrain et droits (Génie civil)", "Land & Rights-of-Way (Civil)", Some("m²"), Some("0")),
    e!(STD_ECCC_GC, "A1", 2, Some("A"), "Acquisizione terreni e indennità", "Landerwerb und Entschädigungen", "Acquisition emprises et indemnités", "Land acquisition & compensation", Some("m²"), Some("01")),

    e!(STD_ECCC_GC, "B", 1, None, "Lavori preparatori", "Vorbereitungsarbeiten", "Travaux préparatoires", "Preparatory Works", Some("m²"), Some("1")),
    e!(STD_ECCC_GC, "B1", 2, Some("B"), "Rilievi, sondaggi e prove portanza VSS", "Bestandesaufnahmen, Sondierungen, VSS-Prüfungen", "Relevés, sondages et essais VSS", "Surveys, boreholes & VSS tests", Some("pz"), Some("101")),
    e!(STD_ECCC_GC, "B2", 2, Some("B"), "Impianto cantiere e gestione traffico", "Baustelleneinrichtung und Verkehrsführung", "Installation chantier et gestion trafic", "Civil site setup & traffic control", Some("gl"), Some("111")),
    e!(STD_ECCC_GC, "B3", 2, Some("B"), "Demolizioni e siti contaminati (OSiti / OPSR)", "Rückbau und Altlasten (AltlV / VVEA)", "Démolitions et sites contaminés (OSites)", "Demolition & contaminated sites (VVEA)", Some("t"), Some("112")),
    e!(STD_ECCC_GC, "B4", 2, Some("B"), "Aggottamenti, wellpoint e trattamento acque (SIA 431)", "Wasserhaltung und Baustellenabwasser (SIA 431)", "Rabattement nappe et traitement eaux (SIA 431)", "Dewatering & site water treatment", Some("gl"), Some("115")),

    e!(STD_ECCC_GC, "L", 1, None, "Opere in terra, scavi e geotecnica", "Erdbau und Spezialtiefbau", "Terrassements et travaux spéciaux", "Earthworks & Geotechnical Engineering", Some("m³"), Some("113")),
    e!(STD_ECCC_GC, "L1", 2, Some("L"), "Movimenti di terra, sterri, riporti e roccia", "Erdbau, Aushub, Dammschüttung und Fels", "Terrassements généraux, remblais et rocher", "Bulk earthworks, embankments & rock", Some("m³"), Some("113")),
    e!(STD_ECCC_GC, "L2", 2, Some("L"), "Fondazioni speciali, pali, paratie e jet-grouting", "Spezialtiefbau, Pfähle, Schlitzwände, Jetting", "Fondations spéciales, pieux et jet-grouting", "Piling, diaphragm walls & grouting", Some("m"), Some("211")),
    e!(STD_ECCC_GC, "L3", 2, Some("L"), "Sostegni scavi, ancoraggi e chiodature", "Baugrubenabschlüsse, Anker und Nagelwände", "Soutènements, tirants d’ancrage et clouage", "Excavation shoring, anchors & soil nails", Some("m²"), Some("171")),
    e!(STD_ECCC_GC, "L4", 2, Some("L"), "Muri di sostegno, terre rinforzate e gabbioni", "Stützmauern, bewehrte Erde und Gabionen", "Murs de soutènement, terre armée, gabions", "Retaining walls, MSE & gabions", Some("m²"), Some("411")),

    e!(STD_ECCC_GC, "M", 1, None, "Opere stradali e di traffico", "Verkehrswegebau (Strasse und Bahn)", "Voies de circulation (route et rail)", "Roads, Paving & Rail Superstructure", Some("m²"), Some("42")),
    e!(STD_ECCC_GC, "M1", 2, Some("M"), "Strati di fondazione stradale e geotessili (VSS)", "Fundationsschichten, Stabilisierung und Vlies", "Fondations routières et géotextiles (VSS)", "Road sub-bases & geotextiles", Some("m³"), Some("421")),
    e!(STD_ECCC_GC, "M2", 2, Some("M"), "Pavimentazioni bituminose e asfalti VSS", "Asphaltbeläge und Fräsarbeiten (VSS)", "Enrobés bitumineux et fraisage (VSS)", "VSS hot-mix & mastic asphalt", Some("m²"), Some("421")),
    e!(STD_ECCC_GC, "M3", 2, Some("M"), "Pavimentazioni in calcestruzzo, pietra e strade rurali", "Betonbeläge, Pflästerungen und Güterstrassen", "Revêtements béton, pavés et routes rurales", "Concrete/stone paving & rural roads", Some("m²"), Some("421")),
    e!(STD_ECCC_GC, "M4", 2, Some("M"), "Cordoli, delimitazioni e barriere di sicurezza (EN 1317)", "Randabschlüsse und Rückhaltesysteme (EN 1317)", "Bordures et glissières de sécurité (EN 1317)", "Kerbs & EN 1317 highway guardrails", Some("m"), Some("421")),
    e!(STD_ECCC_GC, "M5", 2, Some("M"), "Opere ferroviarie, binari e banchine (FFS)", "Gleisbau, Perronanlagen und Bahnbau (SBB)", "Ouvrages ferroviaires, voies et quais (CFF)", "Rail trackwork & station platforms", Some("m"), Some("421")),

    e!(STD_ECCC_GC, "N", 1, None, "Opere idrauliche, canalizzazioni e condotte", "Wasserbau, Kanalisation und Werkleitungen", "Ouvrages hydrauliques, canalisations et réseaux", "Hydraulics, Sewers & Underground Utilities", Some("m"), Some("15")),
    e!(STD_ECCC_GC, "N1", 2, Some("N"), "Canalizzazioni fognarie, drenaggi e relining UV", "Kanalisationen, Entwässerung und UV-Relining", "Canalisations, drainages et chemisage UV", "Sewers, drainage & CIPP relining", Some("m"), Some("151")),
    e!(STD_ECCC_GC, "N2", 2, Some("N"), "Condotte acqua, gas, teleriscaldamento e posa HDD", "Wasser-, Gas-, Fernwärmeleitungen und HDD", "Conduites eau, gaz, CAD et forage HDD", "Water, gas, district heating & HDD", Some("m"), Some("151")),
    e!(STD_ECCC_GC, "N3", 2, Some("N"), "Elettrodotti, cavidotti, linee di contatto e fibra", "Kabelrohrblöcke, Kabelzug MS/NS, Fahrleitungen", "Câbles MT/BT, tubes, caténaires et fibre", "Power cables, ducts, catenary & fibre", Some("m"), Some("153")),
    e!(STD_ECCC_GC, "N4", 2, Some("N"), "Opere idrauliche, arginature e paramassi (UFAM)", "Wasserbau, Hochwasserschutz, Steinschlagschutz", "Hydraulique, berges et pare-pierres (OFEV)", "Flood defences & FOEN rockfall barriers", Some("m"), Some("411")),

    e!(STD_ECCC_GC, "O", 1, None, "Ponti e manufatti d’arte", "Brücken und Kunstbauten", "Ponts et ouvrages d’art", "Bridges & Civil Structures", Some("m²"), Some("21")),
    e!(STD_ECCC_GC, "O1", 2, Some("O"), "Fondazioni, spalle e pile di opere d’arte", "Fundamente, Widerlager und Pfeiler", "Fondations, culées et piles d’ouvrages d’art", "Bridge abutments, footings & piers", Some("m³"), Some("211")),
    e!(STD_ECCC_GC, "O2", 2, Some("O"), "Impalcati da ponte, precompressione, appoggi e giunti", "Brückenüberbau, Vorspannung, Lager und Übergänge", "Tabliers ponts, précontrainte, appuis et joints", "Bridge decks, PT, bearings & joints", Some("m²"), Some("211")),
    e!(STD_ECCC_GC, "O3", 2, Some("O"), "Sottopassi, gallerie artificiali e manufatti", "Unterführungen, Tagbautunnel und Durchlässe", "Passages inférieurs et tranchées couvertes", "Underpasses, cut-and-cover & culverts", Some("m²"), Some("211")),

    e!(STD_ECCC_GC, "P", 1, None, "Opere in sotterraneo e gallerie", "Untertagbau und Tunnel", "Travaux souterrains et tunnels", "Tunnelling & Underground Works", Some("m³"), Some("211")),
    e!(STD_ECCC_GC, "P1", 2, Some("P"), "Scavo in sotterraneo (esplosivo SPV / fresa TBM)", "Untertagbau Vortrieb (Sprengvortrieb / TBM)", "Excavation souterraine (explosif / tunnelier)", "Underground excavation (drill-blast / TBM)", Some("m³"), Some("211")),
    e!(STD_ECCC_GC, "P2", 2, Some("P"), "Rivestimento gallerie, spritzbeton e impermeabilizzazioni", "Tunnelausbau, Spritzbeton und Abdichtungen", "Revêtement tunnels, béton projeté, étanchéité", "Tunnel lining, shotcrete & waterproofing", Some("m²"), Some("211")),

    e!(STD_ECCC_GC, "Q", 1, None, "Impianti d’esercizio e di sicurezza (BSA)", "Betriebs- und Sicherheitsausrüstungen (BSA)", "Équipements d’exploitation et de sécurité (BSA)", "Tunnel & Highway Electromechanical Systems", Some("pz"), Some("421")),
    e!(STD_ECCC_GC, "Q1", 2, Some("Q"), "Illuminazione stradale LED, semafori e segnaletica luminosa", "Strassenbeleuchtung LED und Lichtsignalanlagen", "Éclairage public LED et feux tricolores", "Street lighting & traffic signals", Some("pz"), Some("421")),
    e!(STD_ECCC_GC, "Q2", 2, Some("Q"), "Segnaletica verticale, demarcazioni e telecontrollo", "Signalisation, Markierungen und Leittechnik", "Signalisation routière, marquages et télécontrôle", "Signage, markings & SCADA traffic control", Some("m"), Some("421")),

    e!(STD_ECCC_GC, "R", 1, None, "Ambiente, protezione rumore e sistemazioni esterne", "Umgebung, Umwelt- und Lärmschutz", "Environnement, antibruit et aménagements extérieurs", "Environment, Noise Barriers & Urban Realm", Some("m²"), Some("421")),
    e!(STD_ECCC_GC, "R1", 2, Some("R"), "Pareti antirumore stradali e ferroviarie", "Lärmschutzwände Strasse und Bahn", "Parois antibruit route et rail", "Highway & rail acoustic noise barriers", Some("m²"), Some("421")),
    e!(STD_ECCC_GC, "R2", 2, Some("R"), "Rinaturazione corsi d’acqua e ingegneria naturalistica", "Revitalisierung und Ingenieurbiologie", "Renaturation et génie biologique", "River restoration & bioengineering", Some("m²"), Some("411")),
    e!(STD_ECCC_GC, "R3", 2, Some("R"), "Arredo urbano, parchi gioco e verde stradale", "Stadtmobiliar, Spielplätze und Strassenbegleitgrün", "Mobilier urbain, jeux et espaces verts", "Street furniture, parks & roadside greening", Some("m²"), Some("421")),

    e!(STD_ECCC_GC, "V", 1, None, "Progettazione e direzione lavori Genio civile", "Planung und Bauleitung Tiefbau", "Études et direction travaux Génie civil", "Civil Engineering & Supervision", Some("gl"), Some("29")),
    e!(STD_ECCC_GC, "W", 1, None, "Costi accessori, permessi e prove", "Nebenkosten und Prüfungen", "Frais secondaires et essais", "Permits, Insurance & Testing", Some("gl"), Some("5")),
    e!(STD_ECCC_GC, "Y", 1, None, "Riserve e imprevisti", "Reserve", "Réserves et imprévus", "Contingencies", Some("gl"), Some("6")),
    e!(STD_ECCC_GC, "Z", 1, None, "IVA 8.1%", "MWST 8.1%", "TVA 8.1%", "Swiss VAT 8.1%", Some("gl"), Some("9")),
];

pub fn parse_eccc_standard(raw: Option<&str>) -> Result<&'static str> {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "" | "eccc-e" | "eccc_e" | "ebkp-h" | "ebkph" | "e" | "hochbau" | "edilizia" | "building" => Ok(STD_ECCC_E),
        "eccc-gc" | "eccc_gc" | "ebkp-t" | "ebkpt" | "gc" | "tiefbau" | "genio-civile" | "civil" => Ok(STD_ECCC_GC),
        other => Err(anyhow!(
            "Standard eCCC non valido: '{other}' (atteso eCCC-E / eBKP-H oppure eCCC-GC / eBKP-T)"
        )),
    }
}

pub fn normalize_eccc_standard(raw: Option<&str>) -> &'static str {
    parse_eccc_standard(raw).unwrap_or(STD_ECCC_E)
}

/// Idempotently seeds canonical SN 506 511 (`eCCC-E`) and SN 506 512 (`eCCC-GC`) entries.
pub fn seed_eccc_entries(conn: &Connection) -> Result<usize> {
    conn.execute(
        "DELETE FROM eccc_entries
         WHERE standard = ?1
           AND substr(code, 1, 1) IN ('C','D','E','F','I')",
        [STD_ECCC_GC],
    )?;
    let mut stmt = conn.prepare(
        "INSERT OR REPLACE INTO eccc_entries
         (standard, code, level, parent_code, name_it, name_de, name_fr, name_en, ref_unit, bkp_hint)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
    )?;
    let mut inserted = 0usize;
    for row in ECCC_SEED {
        inserted += stmt.execute(params![
            row.standard,
            row.code,
            row.level,
            row.parent,
            row.it,
            row.de,
            row.fr,
            row.en,
            row.unit,
            row.bkp,
        ])?;
    }
    Ok(inserted)
}

/// Deterministic Swiss BKP / MTK / CPN chapter -> canonical `eCCC-E` or `eCCC-GC` element code mapper.
pub fn suggest_eccc_for_bkp(
    bkp_code: Option<&str>,
    chapter_code: Option<&str>,
    standard: &str,
) -> String {
    let ch = chapter_code.unwrap_or("").trim().to_ascii_uppercase();
    let bkp = bkp_code.unwrap_or("").trim();

    if standard == STD_ECCC_GC {
        if ch.starts_with("MTK-G") {
            let mapped = match ch.as_str() {
                "MTK-G00" => Some("B1"),
                "MTK-G01" => Some("L1"),
                "MTK-G02" | "MTK-G14" => Some("L2"),
                "MTK-G03" | "MTK-G22" => Some("N1"),
                "MTK-G04" | "MTK-G21" => Some("N2"),
                "MTK-G05" => Some("M1"),
                "MTK-G06" => Some("M2"),
                "MTK-G07" => Some("M4"),
                "MTK-G08" => Some("L4"),
                "MTK-G09" | "MTK-G26" => Some("O2"),
                "MTK-G10" | "MTK-G17" | "MTK-G27" => Some("P1"),
                "MTK-G11" | "MTK-G18" => Some("R3"),
                "MTK-G12" => Some("B2"),
                "MTK-G13" => Some("B4"),
                "MTK-G15" | "MTK-G16" => Some("N4"),
                "MTK-G19" => Some("M5"),
                "MTK-G20" => Some("M3"),
                "MTK-G23" => Some("N3"),
                "MTK-G24" => Some("B3"),
                "MTK-G25" => Some("R1"),
                _ => None,
            };
            if let Some(m) = mapped {
                return m.to_string();
            }
        }
        return match bkp {
            s if s.starts_with('0') => "A1",
            "101" => "B1",
            "111" => "B2",
            "112" => "B3",
            "113" => "L1",
            "115" => "B4",
            "151" => "N1",
            "153" => "N3",
            s if s.starts_with("15") => "N2",
            "411" => "L4",
            "421" => "M2",
            s if s.starts_with('2') => "O2",
            s if s.starts_with('4') => "M1",
            s if s.starts_with('5') => "W",
            s if s.starts_with('6') => "Y",
            s if s.starts_with('9') => "Z",
            _ => "L1",
        }
        .to_string();
    }

    // eCCC-E (SN 506 511 / eBKP-H)
    if ch.starts_with("MTK-") {
        let mapped = match ch.as_str() {
            "MTK-E00" | "MTK-I00" | "MTK-G00" | "MTK-R00" => Some("W3"),
            "MTK-E01" | "MTK-G12" => Some("B2"),
            "MTK-E02" | "MTK-R05" | "MTK-R06" | "MTK-G24" => Some("B3"),
            "MTK-E03" | "MTK-G01" => Some("B5"),
            "MTK-E04" | "MTK-E05" | "MTK-E06" | "MTK-E07" | "MTK-E08" | "MTK-R07" | "MTK-R12" => Some("C2"),
            "MTK-E09" | "MTK-E30" => Some("C4"),
            "MTK-E10" | "MTK-R13" => Some("C4.4"),
            "MTK-E11" => Some("F1.1"),
            "MTK-E12" => Some("F1.3"),
            "MTK-E13" | "MTK-R01" | "MTK-R09" => Some("E2.1"),
            "MTK-E14" | "MTK-R02" => Some("E3.1"),
            "MTK-E15" => Some("G5.2"),
            "MTK-E16" | "MTK-E27" | "MTK-R14" => Some("G1"),
            "MTK-E17" => Some("G2.1"),
            "MTK-E18" | "MTK-E19" => Some("G2.2"),
            "MTK-E20" => Some("G3"),
            "MTK-E21" | "MTK-R08" | "MTK-R10" | "MTK-R15" => Some("G5"),
            "MTK-E22" | "MTK-E36" | "MTK-R18" => Some("G6"),
            "MTK-E23" | "MTK-R11" => Some("E1"),
            "MTK-E24" => Some("E3.2"),
            "MTK-E25" => Some("E3.3"),
            "MTK-E26" => Some("H3"),
            "MTK-E28" => Some("I4"),
            "MTK-E29" => Some("H2"),
            "MTK-E31" => Some("E2.3"),
            "MTK-E32" => Some("F2"),
            "MTK-E33" => Some("G5.1"),
            "MTK-E34" => Some("G2.3"),
            "MTK-E35" => Some("D8"),
            "MTK-R16" => Some("V4"),
            "MTK-R19" => Some("C4.2"),
            "MTK-I01" | "MTK-I02" | "MTK-I13" | "MTK-I22" => Some("D1.1"),
            "MTK-I03" | "MTK-I14" => Some("D1.2"),
            "MTK-I04" | "MTK-I18" => Some("D2"),
            "MTK-I05" | "MTK-I06" | "MTK-R04" => Some("D1.3"),
            "MTK-I07" | "MTK-I15" => Some("D7.1"),
            "MTK-I08" => Some("D7.2"),
            "MTK-I09" | "MTK-I21" | "MTK-R03" | "MTK-R17" => Some("D5.1"),
            "MTK-I10" | "MTK-I17" => Some("D5.2"),
            "MTK-I11" | "MTK-I16" | "MTK-I20" => Some("D6"),
            "MTK-I12" => Some("D3"),
            "MTK-I19" => Some("H1"),
            "MTK-G02" | "MTK-G14" => Some("B6"),
            "MTK-G03" | "MTK-G04" | "MTK-G21" | "MTK-G22" | "MTK-G23" => Some("B7"),
            "MTK-G11" | "MTK-G18" | "MTK-G25" => Some("I3"),
            _ => None,
        };
        if let Some(m) = mapped {
            return m.to_string();
        }
    }

    // Classic Swiss BKP (3-digit / 2-digit / 1-digit) -> eCCC-E
    match bkp {
        s if s.starts_with('0') => "A1",
        "101" | "102" => "B1",
        "111" => "B2",
        "112" => "B3",
        "113" | "201" => "B5",
        "114" | "115" | "121" => "B4",
        s if s.starts_with("15") => "B7",
        s if s.starts_with('1') => "B2",
        "211" | "212" | "213" => "C2",
        "214" | "215" => "C4.4",
        "221" => "E3.1",
        "222" => "F1.3",
        "223" => "E3.3",
        "224" | "225" => "F1.1",
        "226" | "227" => "E2.1",
        "228" => "E3.3",
        "231" | "232" | "233" => "D1.1",
        "236" => "D1.2",
        "237" | "248" => "D2",
        "241" | "242" | "243" | "247" => "D5",
        "244" | "245" | "246" => "D6",
        "251" | "252" | "253" => "D7",
        "254" => "D3",
        "256" => "H1",
        "258" => "G5.3",
        "261" | "262" | "263" => "D8",
        "271" => "G1",
        "272" => "G5.2",
        "273" => "G5.1",
        "274" | "275" => "I4",
        "281" | "282" | "283" => "G2",
        "285" => "G3",
        "286" | "287" | "288" | "289" => "G6",
        "291" => "V1",
        "292" => "V2",
        "293" | "294" | "295" => "V3",
        "296" | "297" | "298" => "V4",
        s if s.starts_with('3') => "H1",
        "411" => "I4",
        "421" => "I3",
        "422" => "I2",
        "423" => "H3",
        s if s.starts_with('4') => "I3",
        s if s.starts_with('5') => "W1",
        s if s.starts_with('6') => "Y1",
        s if s.starts_with('9') => "Z1",
        _ => {
            // Fallback from 3-digit CPN chapter code when BKP is absent
            match ch.as_str() {
                "111" | "113" | "114" => "B2",
                "116" | "117" => "B3",
                "121" | "161" | "162" | "164" => "B4",
                "171" | "173" => "B6",
                "181" | "182" | "183" | "184" | "185" => "I2",
                "211" => "B5",
                "237" => "B7",
                "241" | "314" | "315" | "321" => "C2",
                "325" => "H2",
                "334" => "C4.2",
                "335" => "C4.4",
                "342" | "343" | "345" | "346" | "348" => "E2.1",
                "344" | "376" | "378" => "E2.3",
                "347" => "E3.3",
                "351" | "352" | "357" => "F1.3",
                "361" | "363" => "F1.2",
                "362" | "364" => "F1.1",
                "365" | "367" => "F2",
                "368" => "D1.3",
                "371" => "E3.1",
                "381" | "384" => "E3.2",
                "388" => "G5.1",
                "412" | "414" | "451" | "452" | "453" | "454" => "D5",
                "426" | "427" => "D7",
                "461" | "462" | "463" | "464" => "D6",
                s if s.starts_with('5') => "D1.1",
                "611" | "612" => "G5.2",
                "621" | "622" | "624" | "625" => "G5",
                "631" | "643" | "644" => "G1",
                "645" | "661" | "662" | "663" | "664" | "665" | "666" | "667" => "G2",
                "651" | "652" | "653" => "G4",
                "671" | "675" | "676" => "G3",
                "681" | "682" | "683" => "G6",
                "742" | "743" | "744" | "745" | "746" | "747" => "D8",
                "774" => "D3",
                "781" | "782" | "783" | "784" => "D2",
                _ => "C2",
            }
        }
    }
    .to_string()
}

fn pick_lang(lang: &str, it: &str, de: &str, fr: &str, en: &str) -> String {
    match lang.trim().to_ascii_lowercase().as_str() {
        "de" => de.to_string(),
        "fr" => fr.to_string(),
        "en" => en.to_string(),
        _ => it.to_string(),
    }
}

fn dec_or_zero(s: &str) -> Decimal {
    Decimal::from_str(s.trim()).unwrap_or(Decimal::ZERO)
}

impl MetrikaDb {
    /// Search SN 506 511 (`eCCC-E` / `eBKP-H`) and SN 506 512 (`eCCC-GC` / `eBKP-T`) entries.
    pub fn search_eccc(
        &self,
        query: &str,
        standard: Option<&str>,
        level: Option<i32>,
        lang: &str,
        limit: i64,
    ) -> Result<Vec<EcccEntry>> {
        let std_filter = match standard.filter(|s| !s.trim().is_empty()) {
            Some(s) => Some(parse_eccc_standard(Some(s))?),
            None => None,
        };
        let q = query.trim();
        let like = format!("%{q}%");
        let lim = limit.clamp(1, 300);

        let mut sql = String::from(
            "SELECT code, standard, level, parent_code, name_it, name_de, name_fr, name_en, ref_unit, bkp_hint
             FROM eccc_entries WHERE 1=1",
        );
        let mut binds: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(st) = std_filter {
            binds.push(st.to_string().into());
            sql.push_str(&format!(" AND standard = ?{}", binds.len()));
        }
        if let Some(lvl) = level {
            binds.push((lvl as i64).into());
            sql.push_str(&format!(" AND level = ?{}", binds.len()));
        }
        if !q.is_empty() {
            let p = binds.len() + 1;
            binds.push(like.into());
            sql.push_str(&format!(
                " AND (code LIKE ?{p} OR name_it LIKE ?{p} OR name_de LIKE ?{p} OR name_fr LIKE ?{p} OR name_en LIKE ?{p} OR COALESCE(bkp_hint,'') LIKE ?{p})"
            ));
        }
        sql.push_str(&format!(" ORDER BY standard ASC, code ASC LIMIT {lim}"));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(binds.iter()), |r| {
            let name_it: String = r.get(4)?;
            let name_de: String = r.get(5)?;
            let name_fr: String = r.get(6)?;
            let name_en: String = r.get(7)?;
            let name = pick_lang(lang, &name_it, &name_de, &name_fr, &name_en);
            Ok(EcccEntry {
                code: r.get(0)?,
                standard: r.get(1)?,
                level: r.get(2)?,
                parent_code: r.get(3)?,
                name,
                name_it,
                name_de,
                name_fr,
                name_en,
                ref_unit: r.get(8)?,
                bkp_hint: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Assign or clear an explicit `eCCC-E` / `eCCC-GC` code on a document position (with full undo support).
    pub fn set_position_eccc(
        &self,
        actor: &str,
        position_id: i64,
        eccc_code: Option<&str>,
    ) -> Result<DocumentPosition> {
        let (doc_id, old_eccc): (i64, Option<String>) = self.conn.query_row(
            "SELECT document_id, eccc_code FROM document_positions WHERE id = ?1",
            [position_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let clean = eccc_code
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty());
        if let Some(ref c) = clean {
            let exists: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM eccc_entries WHERE code = ?1",
                [c],
                |r| r.get(0),
            )?;
            if exists == 0 {
                return Err(anyhow!(
                    "Codice eCCC '{c}' non riconosciuto nella tabella SN 506 511 / SN 506 512"
                ));
            }
        }
        self.conn.execute(
            "UPDATE document_positions SET eccc_code = ?1 WHERE id = ?2",
            params![clean, position_id],
        )?;
        let undo = serde_json::json!({
            "document_id": doc_id,
            "old_eccc_code": old_eccc,
        })
        .to_string();
        self.log_command(
            actor,
            "position_set_eccc",
            "document_position",
            Some(position_id),
            &format!(
                "Set eCCC code={} on position id={position_id}",
                clean.as_deref().unwrap_or("(auto)")
            ),
            Some(&undo),
        )?;
        let full = self.get_full_document(doc_id)?;
        full.positions
            .into_iter()
            .find(|p| p.id == position_id)
            .ok_or_else(|| anyhow!("Position {position_id} missing"))
    }

    fn build_eccc_report(
        &self,
        standard_raw: Option<&str>,
        scope: &str,
        scope_id: i64,
        lang: &str,
        rows: Vec<(Option<String>, Option<String>, String, Decimal)>,
    ) -> Result<EcccSummaryReport> {
        let std = parse_eccc_standard(standard_raw)?;
        let catalog = self.search_eccc("", Some(std), None, lang, 300)?;
        let meta: BTreeMap<String, &EcccEntry> =
            catalog.iter().map(|e| (e.code.clone(), e)).collect();

        // Aggregate by element code (explicit eccc_code or auto-mapped from BKP / chapter)
        let mut elem_map: BTreeMap<String, (i64, i64, i64, Decimal)> = BTreeMap::new();
        let mut group_map: BTreeMap<String, (i64, i64, i64, Decimal)> = BTreeMap::new();
        let mut total_chf = Decimal::ZERO;
        let mut total_positions = 0i64;

        for (explicit_eccc, bkp, chapter, amount) in rows {
            let (code, is_explicit) = match explicit_eccc
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(c) => (c.to_ascii_uppercase(), true),
                None => (suggest_eccc_for_bkp(bkp.as_deref(), Some(&chapter), std), false),
            };
            let main_group = code.chars().next().map(|c| c.to_string()).unwrap_or_else(|| "C".into());
            total_chf += amount;
            total_positions += 1;

            let e_acc = elem_map.entry(code).or_insert((0, 0, 0, Decimal::ZERO));
            e_acc.0 += 1;
            if is_explicit {
                e_acc.1 += 1;
            } else {
                e_acc.2 += 1;
            }
            e_acc.3 += amount;

            let g_acc = group_map.entry(main_group).or_insert((0, 0, 0, Decimal::ZERO));
            g_acc.0 += 1;
            if is_explicit {
                g_acc.1 += 1;
            } else {
                g_acc.2 += 1;
            }
            g_acc.3 += amount;
        }

        let share = |amt: Decimal| -> Decimal {
            if total_chf != Decimal::ZERO {
                ((amt * dec!(100)) / total_chf).round_dp(2)
            } else {
                Decimal::ZERO
            }
        };

        let groups = group_map
            .into_iter()
            .map(|(code, (cnt, exp, map_c, amt))| {
                let info = meta.get(&code);
                EcccSummaryRow {
                    main_group: code.clone(),
                    level: 1,
                    name: info.map(|i| i.name.clone()).unwrap_or_else(|| code.clone()),
                    ref_unit: info.and_then(|i| i.ref_unit.clone()),
                    code,
                    position_count: cnt,
                    explicit_count: exp,
                    mapped_count: map_c,
                    total_chf: amt.round_dp(2),
                    share_pct: share(amt),
                }
            })
            .collect();

        let elements = elem_map
            .into_iter()
            .map(|(code, (cnt, exp, map_c, amt))| {
                let info = meta.get(&code);
                let main_group = code.chars().next().map(|c| c.to_string()).unwrap_or_else(|| "C".into());
                EcccSummaryRow {
                    main_group,
                    level: info.map(|i| i.level).unwrap_or(2),
                    name: info.map(|i| i.name.clone()).unwrap_or_else(|| code.clone()),
                    ref_unit: info.and_then(|i| i.ref_unit.clone()),
                    code,
                    position_count: cnt,
                    explicit_count: exp,
                    mapped_count: map_c,
                    total_chf: amt.round_dp(2),
                    share_pct: share(amt),
                }
            })
            .collect();

        Ok(EcccSummaryReport {
            standard: std.to_string(),
            scope: scope.to_string(),
            scope_id,
            total_chf: total_chf.round_dp(2),
            total_positions,
            groups,
            elements,
        })
    }

    /// Element-based SN 506 511 (`eCCC-E`) or SN 506 512 (`eCCC-GC`) cost breakdown for one document.
    pub fn document_eccc_summary(
        &self,
        document_id: i64,
        standard: Option<&str>,
        lang: &str,
    ) -> Result<EcccSummaryReport> {
        let mut stmt = self.conn.prepare(
            "SELECT eccc_code, bkp_code, chapter_code, amount
             FROM document_positions
             WHERE document_id = ?1
               AND line_type IN ('cpn', 'reserve_r', 'free', 'regie', 'open_catalog')
               AND is_alternative = 0
               AND UPPER(COALESCE(price_type, 'A')) NOT IN ('I', 'K', 'N')
               AND UPPER(COALESCE(quantity_type, 'A')) NOT IN ('Q', 'R', 'S', 'U')",
        )?;
        let rows: Vec<(Option<String>, Option<String>, String, Decimal)> = stmt
            .query_map([document_id], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    dec_or_zero(&r.get::<_, String>(3)?),
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        self.build_eccc_report(standard, "document", document_id, lang, rows)
    }

    /// Element-based `eCCC-E` / `eCCC-GC` cost breakdown for a project: prefers priced contracts (`CO`),
    /// otherwise uses the latest priced offer (`OF`) so competing offers are never double-counted.
    pub fn project_eccc_summary(
        &self,
        project_id: i64,
        standard: Option<&str>,
        lang: &str,
    ) -> Result<EcccSummaryReport> {
        let priced_co_ids: Vec<i64> = {
            let mut st = self.conn.prepare(
                "SELECT DISTINCT d.id
                 FROM documents d
                 JOIN document_positions p ON p.document_id = d.id
                 WHERE d.project_id = ?1
                   AND d.doc_type = 'CO'
                   AND COALESCE(d.status, '') != 'annullato'
                   AND p.line_type IN ('cpn', 'reserve_r', 'free', 'regie', 'open_catalog')
                   AND p.is_alternative = 0
                   AND CAST(p.amount AS REAL) != 0",
            )?;
            let ids = st
                .query_map([project_id], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };

        let target_doc_ids: Vec<i64> = if !priced_co_ids.is_empty() {
            priced_co_ids
        } else {
            let latest_of: Option<i64> = self
                .conn
                .query_row(
                    "SELECT d.id
                     FROM documents d
                     WHERE d.project_id = ?1
                       AND d.doc_type = 'OF'
                       AND COALESCE(d.status, '') != 'annullato'
                       AND EXISTS (
                           SELECT 1 FROM document_positions p
                           WHERE p.document_id = d.id
                             AND p.line_type IN ('cpn', 'reserve_r', 'free', 'regie', 'open_catalog')
                             AND p.is_alternative = 0
                       )
                     ORDER BY d.updated_at DESC, d.id DESC
                     LIMIT 1",
                    [project_id],
                    |r| r.get(0),
                )
                .ok();
            latest_of.into_iter().collect()
        };

        let mut rows: Vec<(Option<String>, Option<String>, String, Decimal)> = Vec::new();
        for did in target_doc_ids {
            let mut stmt = self.conn.prepare(
                "SELECT eccc_code, bkp_code, chapter_code, amount
                 FROM document_positions
                 WHERE document_id = ?1
                   AND line_type IN ('cpn', 'reserve_r', 'free', 'regie', 'open_catalog')
                   AND is_alternative = 0
                   AND UPPER(COALESCE(price_type, 'A')) NOT IN ('I', 'K', 'N')
                   AND UPPER(COALESCE(quantity_type, 'A')) NOT IN ('Q', 'R', 'S', 'U')",
            )?;
            let doc_rows = stmt
                .query_map([did], |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        dec_or_zero(&r.get::<_, String>(3)?),
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.extend(doc_rows);
        }
        self.build_eccc_report(standard, "project", project_id, lang, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_eccc_seed_search_and_quadrilingual() {
        let db = MetrikaDb::open_in_memory().unwrap();
        let all_e = db.search_eccc("", Some("eCCC-E"), None, "it", 200).unwrap();
        let all_gc = db.search_eccc("", Some("eCCC-GC"), None, "de", 200).unwrap();
        assert!(all_e.len() >= 70, "Expected >= 70 eCCC-E entries, got {}", all_e.len());
        assert!(all_gc.len() >= 30, "Expected >= 30 eCCC-GC entries, got {}", all_gc.len());

        // Official SN 506 512 (eCCC-GC) groups use L..R (+ shared A/B/V/W/Y/Z), never C..I
        let gc_l1: Vec<&str> = all_gc.iter().filter(|e| e.level == 1).map(|e| e.code.as_str()).collect();
        for g in ["L", "M", "N", "O", "P", "Q", "R"] {
            assert!(gc_l1.contains(&g), "Missing official SN 506 512 group {g}");
        }
        assert!(db.search_eccc("", Some("invalid-std"), None, "it", 20).is_err());

        let de_heat = db.search_eccc("Wärmeanlagen", Some("eBKP-H"), None, "de", 20).unwrap();
        assert!(de_heat.iter().any(|e| e.code == "D5" && e.name.contains("Wärmeanlagen")));

        let fr_tun = db.search_eccc("tunnels", Some("eBKP-T"), None, "fr", 20).unwrap();
        assert!(fr_tun.iter().any(|e| e.code == "P" || e.code == "P2"));
    }

    #[test]
    fn test_eccc_auto_mapping_explicit_override_and_summary() {
        let db = MetrikaDb::open_in_memory().unwrap();
        let proj = db
            .create_project("test", "P-ECCC", "Residenza Lugano", None, None, None, None)
            .unwrap();
        let doc = db
            .create_document("test", proj.id, "OF-1", "OF", "Offerta ECCC", None, "it", dec!(8.1))
            .unwrap();

        let p1 = db
            .add_position("test", doc.id, "241", "101.100", "cpn", false, "Calcestruzzo C30/37", Some("m3"), dec!(100), dec!(250), Some("211"))
            .unwrap();
        let p2 = db
            .add_position("test", doc.id, "368", "201.100", "cpn", false, "Impianto fotovoltaico 20 kWp", Some("gl"), dec!(1), dec!(35000), Some("232"))
            .unwrap();
        // Reject unknown/arbitrary eCCC code
        assert!(db.set_position_eccc("test", p2.id, Some("999ZX")).is_err());

        let updated = db.set_position_eccc("test", p2.id, Some("D1.3")).unwrap();
        assert_eq!(updated.eccc_code.as_deref(), Some("D1.3"));
        // Undo restores eccc_code without deleting the position
        db.undo_last_command().unwrap();
        let after_undo = db.get_full_document(doc.id).unwrap();
        assert_eq!(after_undo.positions.len(), 2);
        assert_eq!(after_undo.positions.iter().find(|p| p.id == p2.id).unwrap().eccc_code, None);

        // Re-apply D1.3
        db.set_position_eccc("test", p2.id, Some("D1.3")).unwrap();
        assert_eq!(p1.eccc_code, None);

        // Excluded quantity_type 'Q' must NOT be counted in eCCC total
        let p3 = db
            .add_position("test", doc.id, "241", "102.100", "cpn", false, "Posizione Q esclusa", Some("m3"), dec!(10), dec!(200), Some("211"))
            .unwrap();
        db.update_position_metadata("test", p3.id, Some("A"), Some("Q"), Some("")).unwrap();

        let report = db.document_eccc_summary(doc.id, Some("eCCC-E"), "it").unwrap();
        assert_eq!(report.total_chf, dec!(60000.00));
        assert_eq!(report.total_positions, 2);
        assert_eq!(report.groups.len(), 2);

        // Empty draft CO must not wipe out priced OF in project_eccc_summary
        let _draft_co = db
            .create_document("test", proj.id, "CO-DRAFT", "CO", "Contratto vuoto", None, "it", dec!(8.1))
            .unwrap();
        let p_rep = db.project_eccc_summary(proj.id, Some("eCCC-E"), "de").unwrap();
        assert_eq!(p_rep.total_chf, dec!(60000.00));
        assert!(p_rep.groups.iter().any(|g| g.code == "D" && g.name == "Technik"));
    }
}
