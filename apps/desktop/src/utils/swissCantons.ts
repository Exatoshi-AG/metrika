export interface SwissCantonOption {
  code: string;
  name: string;
  factor: number;
}

/**
 * All 26 Swiss Cantons with indicative BFS-aligned regional construction cost factors
 * (1.00 = Bern / Swiss median). Non-binding market reference.
 */
export const SWISS_26_CANTONS: SwissCantonOption[] = [
  { code: 'TI', name: 'Ticino', factor: 0.92 },
  { code: 'ZH', name: 'Zürich', factor: 1.08 },
  { code: 'GE', name: 'Genève', factor: 1.13 },
  { code: 'VD', name: 'Vaud', factor: 1.06 },
  { code: 'BE', name: 'Bern / Berne', factor: 1.00 },
  { code: 'BS', name: 'Basel-Stadt', factor: 1.07 },
  { code: 'BL', name: 'Basel-Landschaft', factor: 1.03 },
  { code: 'ZG', name: 'Zug', factor: 1.09 },
  { code: 'LU', name: 'Luzern', factor: 1.01 },
  { code: 'AG', name: 'Aargau', factor: 1.02 },
  { code: 'SG', name: 'St. Gallen', factor: 0.99 },
  { code: 'GR', name: 'Graubünden / Grigioni', factor: 0.98 },
  { code: 'VS', name: 'Valais / Wallis', factor: 0.96 },
  { code: 'FR', name: 'Fribourg / Freiburg', factor: 0.98 },
  { code: 'NE', name: 'Neuchâtel', factor: 0.97 },
  { code: 'SO', name: 'Solothurn', factor: 0.99 },
  { code: 'SZ', name: 'Schwyz', factor: 1.04 },
  { code: 'TG', name: 'Thurgau', factor: 0.98 },
  { code: 'SH', name: 'Schaffhausen', factor: 1.00 },
  { code: 'NW', name: 'Nidwalden', factor: 1.01 },
  { code: 'OW', name: 'Obwalden', factor: 0.99 },
  { code: 'GL', name: 'Glarus', factor: 0.97 },
  { code: 'AR', name: 'Appenzell Ausserrhoden', factor: 0.97 },
  { code: 'AI', name: 'Appenzell Innerrhoden', factor: 0.97 },
  { code: 'UR', name: 'Uri', factor: 0.96 },
  { code: 'JU', name: 'Jura', factor: 0.94 },
];

/** All 16 German Federal States (Bundesländer) — BKI/Destatis indicative factors (1.00 = NRW). */
export const DE_16_BUNDESLAENDER: SwissCantonOption[] = [
  { code: 'DE-BY', name: 'Bayern', factor: 1.09 },
  { code: 'DE-HH', name: 'Hamburg', factor: 1.08 },
  { code: 'DE-BW', name: 'Baden-Württemberg', factor: 1.07 },
  { code: 'DE-HE', name: 'Hessen', factor: 1.06 },
  { code: 'DE-BE', name: 'Berlin', factor: 1.04 },
  { code: 'DE-NW', name: 'Nordrhein-Westfalen', factor: 1.00 },
  { code: 'DE-RP', name: 'Rheinland-Pfalz', factor: 0.99 },
  { code: 'DE-SH', name: 'Schleswig-Holstein', factor: 0.99 },
  { code: 'DE-NI', name: 'Niedersachsen', factor: 0.98 },
  { code: 'DE-HB', name: 'Bremen', factor: 0.98 },
  { code: 'DE-SL', name: 'Saarland', factor: 0.96 },
  { code: 'DE-BB', name: 'Brandenburg', factor: 0.95 },
  { code: 'DE-SN', name: 'Sachsen', factor: 0.93 },
  { code: 'DE-TH', name: 'Thüringen', factor: 0.92 },
  { code: 'DE-MV', name: 'Mecklenburg-Vorpommern', factor: 0.92 },
  { code: 'DE-ST', name: 'Sachsen-Anhalt', factor: 0.91 },
];

/** All 20 Italian Regions — indicative public works regional factors (1.00 = Piemonte/Toscana). */
export const IT_20_REGIONI: SwissCantonOption[] = [
  { code: 'IT-TAA', name: 'Trentino-Alto Adige', factor: 1.07 },
  { code: 'IT-VDA', name: 'Valle d’Aosta', factor: 1.06 },
  { code: 'IT-LOM', name: 'Lombardia', factor: 1.05 },
  { code: 'IT-LAZ', name: 'Lazio', factor: 1.02 },
  { code: 'IT-LIG', name: 'Liguria', factor: 1.02 },
  { code: 'IT-VEN', name: 'Veneto', factor: 1.01 },
  { code: 'IT-EMR', name: 'Emilia-Romagna', factor: 1.01 },
  { code: 'IT-PIE', name: 'Piemonte', factor: 1.00 },
  { code: 'IT-FVG', name: 'Friuli-Venezia Giulia', factor: 1.00 },
  { code: 'IT-TOS', name: 'Toscana', factor: 1.00 },
  { code: 'IT-MAR', name: 'Marche', factor: 0.96 },
  { code: 'IT-SAR', name: 'Sardegna', factor: 0.96 },
  { code: 'IT-UMB', name: 'Umbria', factor: 0.95 },
  { code: 'IT-ABR', name: 'Abruzzo', factor: 0.94 },
  { code: 'IT-CAM', name: 'Campania', factor: 0.92 },
  { code: 'IT-PUG', name: 'Puglia', factor: 0.91 },
  { code: 'IT-SIC', name: 'Sicilia', factor: 0.91 },
  { code: 'IT-MOL', name: 'Molise', factor: 0.90 },
  { code: 'IT-BAS', name: 'Basilicata', factor: 0.90 },
  { code: 'IT-CAL', name: 'Calabria', factor: 0.89 },
];
