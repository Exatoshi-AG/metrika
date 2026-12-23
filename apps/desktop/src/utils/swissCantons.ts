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
