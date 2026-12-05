import { GFM, parser } from "@lezer/markdown";

export const markdownSyntax = parser.configure(GFM);
