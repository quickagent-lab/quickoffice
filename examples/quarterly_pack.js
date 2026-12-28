// Cross-Document Quarterly Pack — 1 JS-VM turn builds Excel + Word + Native Editable PPTX!
// Run: quickoffice run examples/quarterly_pack.js --workspace ./out

const quarters = [
  { name: "Q1", rev: 1240, cost: 720 },
  { name: "Q2", rev: 1580, cost: 810 },
  { name: "Q3", rev: 1920, cost: 940 },
  { name: "Q4", rev: 2450, cost: 1080 },
];

// 1. Build Excel workbook with live SUM & margin formulas
const cells = {
  "A1": { raw: "Quarter" },
  "B1": { raw: "Revenue ($k)" },
  "C1": { raw: "Cost ($k)" },
  "D1": { raw: "Profit ($k)" },
};
for (let i = 0; i < quarters.length; i++) {
  const row = i + 2;
  cells[`A${row}`] = { raw: quarters[i].name };
  cells[`B${row}`] = { raw: String(quarters[i].rev) };
  cells[`C${row}`] = { raw: String(quarters[i].cost) };
  cells[`D${row}`] = { raw: `=B${row}-C${row}` };
}
cells["A6"] = { raw: "Full Year" };
cells["B6"] = { raw: "=SUM(B2:B5)" };
cells["C6"] = { raw: "=SUM(C2:C5)" };
cells["D6"] = { raw: "=SUM(D2:D5)" };

excel.create_xlsx({
  path: "FY2026_Financials.xlsx",
  overwrite: true,
  workbook: { sheets: [{ name: "Summary", cells }] },
});
const sheet = excel.read_range({ path: "FY2026_Financials.xlsx", sheet: "Summary", range: "A1:D6" });

// 2. Build formatted Word executive summary
const totalRev = quarters.reduce((a, q) => a + q.rev, 0);
const totalProfit = quarters.reduce((a, q) => a + (q.rev - q.cost), 0);
word.create_docx({
  path: "FY2026_Report.docx",
  title: "FY2026 Financial Performance Report",
  blocks: [
    { id: "h1", type: "heading", level: 1, runs: [{ text: "FY2026 Financial Performance Report" }] },
    { id: "p1", type: "paragraph", runs: [{ text: `Full-year revenue reached $${totalRev}k with $${totalProfit}k operating profit (+97.6% Q4 vs Q1).` }] },
    { id: "h2", type: "heading", level: 2, runs: [{ text: "Key Highlights" }] },
    { id: "p2", type: "paragraph", runs: [{ text: "All figures reconciled directly from FY2026_Financials.xlsx inside QuickOffice's embedded Rust JS-VM." }] }
  ],
});

// 3. Compile SVG layout directly into a 100% native, editable PowerPoint slide!
ppt.compose_svg({
  path: "FY2026_Deck.pptx",
  mode: "create",
  slides: [{
    svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
      <rect x="0" y="0" width="1280" height="720" fill="#0f172a"/>
      <text x="80" y="130" font-size="48" font-weight="bold" fill="#f8fafc">FY2026 Executive Review</text>
      <text x="80" y="182" font-size="22" fill="#94a3b8">Generated natively by QuickOffice — Zero MS Office, Zero LibreOffice</text>
      <rect x="80" y="240" width="520" height="190" rx="18" fill="#1e293b"/>
      <text x="115" y="305" font-size="22" fill="#94a3b8">Total Revenue</text>
      <text x="115" y="385" font-size="56" font-weight="bold" fill="#10b981">$${totalRev}k</text>
      <rect x="650" y="240" width="520" height="190" rx="18" fill="#1e293b"/>
      <text x="685" y="305" font-size="22" fill="#94a3b8">Operating Profit</text>
      <text x="685" y="385" font-size="56" font-weight="bold" fill="#38bdf8">$${totalProfit}k</text>
    </svg>`
  }],
});

({
  xlsx: "FY2026_Financials.xlsx",
  docx: "FY2026_Report.docx",
  pptx: "FY2026_Deck.pptx",
  excel_rows: sheet.rows ? sheet.rows.length : 0,
  totalRev,
  totalProfit,
});
