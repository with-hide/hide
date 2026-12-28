import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { renderMarkdown } from "./markdown";

// Whether the page is inside the iOS or the Android app, which opens only https outside (`webAddress`).
const app = vi.hoisted(() => ({ inside: false }));
vi.mock("./appHost", () => ({ appHost: () => app.inside }));

const html = (text: string) => renderToStaticMarkup(<>{renderMarkdown(text)}</>);
const html2 = (text: string) => renderToStaticMarkup(<>{renderMarkdown(text, { html: true })}</>);

describe("renderMarkdown", () => {
  it("draws the syntax an agent writes and drops its marks", () => {
    const out = html("## 결과\n\n**굵게**, *기울임*, `code`, ~~취소~~\n\n- 하나\n- 둘\n\n1. 첫째\n2. 둘째\n\n> 인용\n\n```ts\nconst a = 1;\n```");
    expect(out).toContain('<p class="whitespace-pre-line font-semibold" data-markdown-heading="2">결과</p>');
    expect(out).toContain('<strong class="font-semibold">굵게</strong>');
    expect(out).toContain("<em>기울임</em>");
    // A closing run after punctuation with a Korean particle right behind it (operator report 2026-12-08).
    expect(html("**원칙 지도(18번)**도 맞췄습니다")).toContain('<strong class="font-semibold">원칙 지도(18번)</strong>도 맞췄습니다');
    expect(out).toContain('<code class="rounded-xs border border-hairline bg-secondary px-xs py-xxs font-mono text-[length:calc(var(--code-scale)*1em)]">code</code>');
    expect(out).toContain("<s>취소</s>");
    expect(out).toMatch(/<ul[^>]*><li[^>]*><p[^>]*>하나<\/p><\/li><li[^>]*><p[^>]*>둘<\/p><\/li><\/ul>/);
    expect(out).toMatch(/<ol start="1"[^>]*>/);
    expect(out).toContain("인용</p></blockquote>");
    expect(out).toMatch(/<pre[^>]*>const a = 1;<\/pre>/);
    expect(out).not.toMatch(/\*\*|##|```|~~/);
  });

  it("draws a code block as the desktop does, under a head row naming its language or saying it is code, with no 복사 on the phone (Doop N 1 나)", () => {
    const out = html("```ts\nconst a = 1;\n```\n\n```\nls -la\n```");
    expect(out.match(/data-code-block-language="[^"]*">[^<]*</g)).toEqual(['data-code-block-language="ts">ts<', 'data-code-block-language="">Code<']);
    expect(out).toMatch(/<pre[^>]*>const a = 1;<\/pre>/);
    expect(out).toMatch(/<pre[^>]*>ls -la<\/pre>/);
    expect(out).not.toContain("data-copy-words");
  });

  it("draws a web link of every form as a link opened outside the page, its words kept, and an image as its description", () => {
    const out = html("[문서](https://example.com/docs) ![그림](https://example.com/a.png) <https://example.com/auto> https://example.com/bare");
    expect(out).toMatch(/<a href="https:\/\/example.com\/docs" target="_blank" rel="noopener noreferrer"[^>]*>문서<\/a>/);
    expect(out).toMatch(/<a href="https:\/\/example.com\/auto" target="_blank"[^>]*>https:\/\/example.com\/auto<\/a>/);
    expect(out).toMatch(/<a href="https:\/\/example.com\/bare" target="_blank"[^>]*>https:\/\/example.com\/bare<\/a>/);
    expect(out).not.toContain("&lt;");
    expect(out).toContain("<span>그림</span>");
    expect(out).not.toContain("<img");
  });

  it("keeps the words of a link whose words are its address, and opens the link's own target", () => {
    const address = "https://mail.naver.com/v2/read/0/108577";
    expect(html(`링크: [${address}](${address})`)).toBe(`<p class="whitespace-pre-line">링크: <a href="${address}" target="_blank" rel="noopener noreferrer" class="text-file-blue underline underline-offset-2" data-markdown-html="a">${address}</a></p>`);
    expect(html("[https://a.example](https://b.example/)")).toMatch(/<a href="https:\/\/b.example\/"[^>]*>https:\/\/a.example<\/a>/);
  });

  it("keeps an http link as its text inside the app, which opens only https outside, and as a link on the browser page", () => {
    const text = "[문서](http://example.com/docs) http://example.com/bare https://example.com/s";
    expect(html(text)).toMatch(/<a href="http:\/\/example.com\/docs"[^>]*>문서<\/a>/);
    app.inside = true;
    try {
      const out = html(text);
      expect(out).not.toContain("http://example.com/docs");
      expect(out).toContain("<span>문서</span>");
      expect(out).toContain('<span data-markdown-url="true">http://example.com/bare</span>');
      expect(out).toMatch(/<a href="https:\/\/example.com\/s"[^>]*>https:\/\/example.com\/s<\/a>/);
    } finally {
      app.inside = false;
    }
  });

  it("draws an address inside a link's words, emphasized or between brackets, as words of that one link", () => {
    for (const shown of ["**https://a.example**", "<https://a.example>"]) {
      const out = html(`[${shown}](https://b.example/)`);
      expect(out.match(/<a /g)).toHaveLength(1);
      expect(out).toMatch(/<a href="https:\/\/b.example\/"[^>]*>.*https:\/\/a.example.*<\/a>/);
    }
  });

  it("opens a www address over https everywhere, and an e-mail address as mailto on the browser page but not in the apps", () => {
    const text = "www.example.com/a mail.naver@example.com";
    const page = html(text);
    expect(page).toMatch(/<a href="https:\/\/www.example.com\/a"[^>]*>www.example.com\/a<\/a>/);
    expect(page).toMatch(/<a href="mailto:mail.naver@example.com"[^>]*>mail.naver@example.com<\/a>/);
    app.inside = true;
    try {
      const inApp = html(text);
      expect(inApp).toMatch(/<a href="https:\/\/www.example.com\/a"/);
      expect(inApp).toContain('<span data-markdown-url="true">mail.naver@example.com</span>');
    } finally {
      app.inside = false;
    }
  });

  it("keeps an address that is no web page as its text", () => {
    const out = html("[스크립트](javascript:alert(1)) [파일](notes.md)");
    expect(out).not.toContain("<a");
    expect(out).toContain("<span>스크립트</span>");
    expect(out).toContain("<span>파일</span>");
  });

  it("draws a part over the letters of its token whatever marks they hold, once, and loses no word beside it", () => {
    const drawn = (text: string, token: string, at?: number[]) => renderToStaticMarkup(<>{renderMarkdown(text, { parts: [{ token, at, node: <b>part</b> }] })}</>);
    const words = (out: string) => out.replace(/<[^>]*>/g, "");
    // Its own marks, a mark of what it stands in, a link's address, a mark that pairs with one outside it.
    expect(words(drawn("앞 `a.md` 뒤", "`a.md`", [2]))).toBe("앞 part 뒤");
    expect(words(drawn("**`a.md` 뒤**", "**`a.md`", [0]))).toBe("part 뒤");
    expect(words(drawn("앞 https://a.example/x 뒤", "https://a.example/x", [2]))).toBe("앞 part 뒤");
    expect(words(drawn("앞 @m(1 *a) 가* 뒤", "@m(1 *a)"))).toBe("앞 part 가 뒤");
    // In code a token is code, unless its place there was given.
    expect(words(drawn("`x a.md` 뒤", "a.md"))).toBe("x a.md 뒤");
    expect(words(drawn("`x a.md` 뒤", "a.md", [3]))).toBe("x part 뒤");
  });

  it("lights a stretch across the marks inside it", () => {
    const out = renderToStaticMarkup(<>{renderMarkdown("답은 **자정**이에요.", { mark: { from: 1, to: 9 } })}</>);
    expect([...out.matchAll(/<mark[^>]*>([^<]*)<\/mark>/g)].map(([, lit]) => lit)).toEqual(["은 ", "자정", ""].filter(Boolean));
    expect(out.replace(/<[^>]*>/g, "")).toBe("답은 자정이에요.");
  });

  // Review 2026-12-29: brackets and tags an agent names in prose went from the phone's messages with the editor.
  it("keeps brackets that name no address and tags as written, and opens a link by its definition", () => {
    const words = (text: string) => html(text).replace(/<[^>]*>/g, "").replaceAll("&lt;", "<").replaceAll("&gt;", ">");
    for (const text of ["args[0] 와 [TODO] 그리고 [Image #1] 확인", "[a][b] 또는 ![c]", "Vec<i> 는 <details> 로 감싸요", "<!-- 메모 -->"]) expect(words(text)).toBe(text);
    const linked = html("[문서][1] 와 [둘]\n\n[1]: https://a.example/doc\n[둘]: https://b.example/");
    expect(linked).toMatch(/<a href="https:\/\/a.example\/doc"[^>]*>문서<\/a>/);
    expect(linked).toMatch(/<a href="https:\/\/b.example\/"[^>]*>둘<\/a>/);
    expect(words("![](docs/shot.png)")).toBe("shot.png");
    expect(html("| a |\n|---|\n| 하나<br>둘 |")).toMatch(/하나<br\/>둘/);
    expect(renderToStaticMarkup(<>{renderMarkdown("앞 \\@QZ 뒤", { parts: [{ token: "@QZ", node: <b>part</b> }] })}</>)).toContain("앞 <b>part</b> 뒤");
  });

  it("draws a task's box in the place of its mark", () => {
    const out = html("- [x] 끝난 일\n- [ ] 남은 일");
    expect([...out.matchAll(/role="checkbox" aria-checked="(true|false)"/g)].map(([, done]) => done)).toEqual(["true", "false"]);
    expect(out.replace(/<[^>]*>/g, "")).toBe(" 끝난 일 남은 일");
    expect(out.match(/list-none/g)).toHaveLength(2);
  });

  it("draws a table as rows of cells and escapes raw HTML", () => {
    const out = html("| 이름 | 값 |\n| --- | --- |\n| a | **1** |\n\n<script>alert(1)</script>");
    expect(out).toMatch(/<th[^>]*>이름<\/th><th[^>]*>값<\/th>/);
    expect(out).toMatch(/<td[^>]*>a<\/td><td[^>]*><strong[^>]*>1<\/strong><\/td>/);
    expect(out).not.toContain("---");
    expect(out).toContain("&lt;script&gt;");
  });

  /** Each row of the drawn table as `tag[align]:text` cells. */
  const tableRows = (text: string, options: Parameters<typeof renderMarkdown>[1] = {}) => {
    const out = renderToStaticMarkup(<>{renderMarkdown(text, options)}</>);
    return Array.from(out.matchAll(/<tr[^>]*>(.*?)<\/tr>/g), ([, row]) =>
      Array.from(row!.matchAll(/<(th|td) class="([^"]*)"[^>]*>(.*?)<\/\1>/g), ([, tag, classes, inner]) => {
        const align = classes!.split(" ").find((name) => ["text-left", "text-center", "text-right"].includes(name))?.slice(5);
        return `${tag}[${align}]:${inner}`;
      }),
    );
  };

  it("aligns each column as its delimiter mark says, header and body alike", () => {
    expect(tableRows("| a | b | c | d |\n|:---|:---:|---:|---|\n| 1 | 2 | 3 | 4 |")).toEqual([
      ["th[left]:a", "th[center]:b", "th[right]:c", "th[left]:d"],
      ["td[left]:1", "td[center]:2", "td[right]:3", "td[left]:4"],
    ]);
  });

  it("keeps an empty cell in its column, fills a short row and cuts a long one to the header's columns", () => {
    expect(tableRows("|  | b | c |\n|---|---|:-:|\n| 1 |  | 3 |\n| only |\n| x | y | z | extra |")).toEqual([
      ["th[left]:", "th[left]:b", "th[center]:c"],
      ["td[left]:1", "td[left]:", "td[center]:3"],
      ["td[left]:only", "td[left]:", "td[center]:"],
      ["td[left]:x", "td[left]:y", "td[center]:z"],
    ]);
  });

  it("reads an escaped pipe as text inside its cell, in code too, and a row without outer pipes as the same row", () => {
    expect(tableRows("a | b\n--- | ---:\nx \\| y | `p \\| q`")).toEqual([
      ["th[left]:a", "th[right]:b"],
      ["td[left]:x | y", 'td[right]:<code class="rounded-xs border border-hairline bg-secondary px-xs py-xxs font-mono text-[length:calc(var(--code-scale)*1em)]">p | q</code>'],
    ]);
    // Outside a table a code span keeps its backslash, as GFM reads it.
    expect(html("`p \\| q`")).toContain(">p \\| q</code>");
  });

  it("draws a link with the address the caller's rule keeps, and the web's rule by default", () => {
    const text = "| a |\n|---|\n| [노트](notes.md) <a href=\"docs/x.md\">x</a> [웹](https://example.com/w) |";
    const [, web] = tableRows(text, { html: true });
    expect(web![0]).not.toContain("<a href=\"notes.md\"");
    expect(web![0]).toContain("<span>노트</span>");
    expect(web![0]).toMatch(/<a href="https:\/\/example.com\/w"/);
    const [, live] = tableRows(text, { html: true, link: (raw) => raw.trim() });
    expect(live![0]).toMatch(/<a href="notes.md"[^>]*>노트<\/a>/);
    expect(live![0]).toMatch(/<a href="docs\/x.md"[^>]*>x<\/a>/);
  });

  it("draws a cell's emphasis, code and, with HTML on, its links and line breaks", () => {
    const [, row] = tableRows("| a | b |\n|---|---|\n| **굵게** `c` | [링크](https://example.com/x)<br>다음 |", { html: true });
    expect(row).toEqual([
      'td[left]:<strong class="font-semibold">굵게</strong> <code class="rounded-xs border border-hairline bg-secondary px-xs py-xxs font-mono text-[length:calc(var(--code-scale)*1em)]">c</code>',
      expect.stringMatching(/^td\[left\]:<a href="https:\/\/example.com\/x"[^>]*>링크<\/a><br\/>다음$/),
    ]);
  });

  it("draws a pull request body's allowed HTML as elements, folding a details box around the Markdown inside it", () => {
    const body = "<details>\n<summary>Logs <b>here</b></summary>\n\n**inside** it\n\n</details>\n\nline<br>next <kbd>⌘K</kbd> H<sub>2</sub>O x<sup>2</sup> <i>it</i> <code>c</code>\n\n<p>para</p>\n\n<img src=\"https://example.com/a.png?x=1&amp;y=2\" alt=\"shot\" width=\"300\">\n\n<a href=\"https://example.com/docs\">docs</a> [md](https://example.com/md) ![pic](https://example.com/p.png)\n\n<!-- hidden -->";
    const out = html2(body);
    expect(out).toMatch(/<details[^>]*><summary[^>]*>Logs <strong[^>]*>here<\/strong><\/summary><p[^>]*><strong[^>]*>inside<\/strong> it<\/p><\/details>/);
    expect(out).toContain("line<br/>next");
    expect(out).toMatch(/<kbd[^>]*>⌘K<\/kbd>/);
    expect(out).toContain("H<sub>2</sub>O x<sup>2</sup> <em>it</em>");
    expect(out).toMatch(/<code[^>]*>c<\/code>/);
    expect(out).toMatch(/<p[^>]*>para<\/p>/);
    expect(out).toMatch(/<img src="https:\/\/example.com\/a.png\?x=1&amp;y=2" alt="shot" width="300"/);
    expect(out).toMatch(/<a href="https:\/\/example.com\/docs" target="_blank" rel="noopener noreferrer"[^>]*>docs<\/a>/);
    expect(out).toMatch(/<a href="https:\/\/example.com\/md"[^>]*>md<\/a>/);
    expect(out).toMatch(/<img src="https:\/\/example.com\/p.png" alt="pic"/);
    expect(out).not.toContain("hidden");
  });

  it("leaves a script, a frame, a style, an event attribute, a javascript: link and any other tag as text in a pull request body", () => {
    const body = "<script>alert(1)</script>\n\n<iframe src=\"https://example.com\"></iframe>\n\n<style>p{}</style>\n\nx <img src=\"https://example.com/a.png\" onerror=\"alert(1)\"> <a href=\"javascript:alert(1)\">go</a> <b onclick=\"x()\">b</b> <span>s</span> <a href=\"/relative\">r</a> [j](javascript:alert(1))";
    const out = html2(body);
    for (const literal of ["&lt;script&gt;", "&lt;iframe", "&lt;style&gt;", "onerror=", "&lt;a href=&quot;javascript:", "onclick=", "&lt;span&gt;", "&lt;a href=&quot;/relative&quot;&gt;"]) expect(out).toContain(literal);
    expect(out).not.toMatch(/<(script|iframe|style)/);
    expect(out).not.toMatch(/<a [^>]*href="(javascript|\/relative)/);
    expect(out).not.toMatch(/<img /);
    // A name the allow-list only inherits is no tag, and its text stays.
    expect(html2("<constructor a>hello</constructor> tail")).toContain("hello");
    // A picture loads only over https from a public host; a number-spelled loopback is still loopback.
    for (const src of ["http://example.com/a.png", "https://127.0.0.1/a.png", "https://2130706433/a.png", "https://192.168.1.2/a.png", "https://localhost/a.png", "https://[::1]/a.png", "https://router.local/a.png", "https://localhost./a.png", "https://printer.local./a.png"]) {
      expect(html2(`<img src="${src}" alt="x"> ![y](${src})`)).not.toMatch(/<img /);
    }
    // Nesting has a bound: past it an opening tag is text.
    expect(html2("<b>".repeat(5000) + "deep")).toContain("deep");
    // The phone's messages keep every tag as text.
    expect(html("<b>bold</b> <img src=\"https://example.com/a.png\">")).not.toMatch(/<strong|<img/);
  });
});

