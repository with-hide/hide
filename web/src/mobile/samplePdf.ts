// A small PDF written by hand, for the sample host's result and the gallery's: each page's lines in Helvetica, the font every reader has.
// Its words are the file's own, as a file an agent made would be, so they are not translated.

type Line = { at: [x: number, y: number]; size: number; text: string; bold?: boolean };

/** A4 in points. */
const PAGE = { width: 595, height: 842 };

export function writePdf(pages: readonly (readonly Line[])[]): string {
  const objects: string[] = [];
  const add = (body: string) => objects.push(body);
  const kids = pages.map((_, index) => `${5 + index * 2} 0 R`).join(" ");
  add("<< /Type /Catalog /Pages 2 0 R >>");
  add(`<< /Type /Pages /Kids [${kids}] /Count ${pages.length} >>`);
  add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
  add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>");
  pages.forEach((lines, index) => {
    const drawn = lines.map(({ at, size, text, bold }) => `BT /${bold ? "B" : "R"} ${size} Tf ${at[0]} ${PAGE.height - at[1]} Td (${text.replace(/[\\()]/g, "\\$&")}) Tj ET`).join("\n");
    add(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${PAGE.width} ${PAGE.height}] /Resources << /Font << /R 3 0 R /B 4 0 R >> >> /Contents ${6 + index * 2} 0 R >>`);
    add(`<< /Length ${drawn.length} >>\nstream\n${drawn}\nendstream`);
  });
  let file = "%PDF-1.4\n";
  const offsets = objects.map((body, index) => {
    const offset = file.length;
    file += `${index + 1} 0 obj\n${body}\nendobj\n`;
    return offset;
  });
  const table = file.length;
  file += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${offsets.map((offset) => `${String(offset).padStart(10, "0")} 00000 n \n`).join("")}`;
  return `${file}trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`;
}

const row = (y: number, item: string, count: string, price: string, bold = false): Line[] => [
  { at: [56, y], size: 13, text: item, bold },
  { at: [340, y], size: 13, text: count },
  { at: [450, y], size: 13, text: price, bold },
];

/** A three-page quote, as an agent would leave one. */
export const sampleQuote = (): string => writePdf([
  [
    { at: [56, 90], size: 26, text: "Quote", bold: true },
    { at: [56, 116], size: 12, text: "21 Dec 2026 - Checkout screens" },
    ...row(176, "Item", "Qty", "Price", true),
    ...row(210, "Screen design", "1", "500.00"),
    ...row(244, "Cart development", "1", "1,200.00"),
    ...row(278, "Tests and release", "1", "300.00"),
    ...row(320, "Total", "", "2,000.00", true),
    { at: [56, 372], size: 12, text: "Tax not included. Valid for 30 days." },
  ],
  [
    { at: [56, 90], size: 22, text: "Scope", bold: true },
    { at: [56, 130], size: 13, text: "1. Order summary with the right total" },
    { at: [56, 156], size: 13, text: "2. Payment method and receipt" },
    { at: [56, 182], size: 13, text: "3. Screens for phones and desktops" },
  ],
  [
    { at: [56, 90], size: 22, text: "Schedule", bold: true },
    { at: [56, 130], size: 13, text: "Week 1  Design review" },
    { at: [56, 156], size: 13, text: "Week 2  Development" },
    { at: [56, 182], size: 13, text: "Week 3  Tests and release" },
  ],
]);
