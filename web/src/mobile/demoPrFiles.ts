// The changed lines of the sample pull requests' files (`demoData.ts`, `prsFrame`), as the hunks a computer sends (`read_pr_file`), by
// path. A card's counts are its hunks' own, so the numbers on a row are the lines its page shows. Sample code is sample code in every
// language.

import { patchLines } from "../editor/patch";

export const PR_HUNKS: Readonly<Record<string, string>> = {
  "src/path.rs": `@@ -12,7 +12,11 @@
 /// The names a path is made of, on every system.
 fn parts(path: &str) -> Vec<&str> {
-    path.split("/")
-        .collect()
+    // A Windows path writes its separator as \`\\\`.
+    path
+        .split(['/', '\\\\'])
+        .filter(|part| !part.is_empty())
+        .collect()
+
 }
`,
  "src/wire.rs": `@@ -40,6 +40,8 @@ impl Wire {
     pub fn path(&self) -> String {
-        self.path.display().to_string()
+        let parts = parts(&self.path);
+        // The other side joins them with its own separator.
+        parts.join("/")
     }
 }
@@ -71,3 +73,4 @@ mod tests {
     fn a_path_reads_back() {
-        assert_eq!(wire("a/b").path(), "a/b");
+        for path in ["a/b", "a\\\\b"] {
+            assert_eq!(wire(path).path(), "a/b");
+        }
     }
`,
  "tests/path.rs": `@@ -0,0 +1,7 @@
+use demo::path::parts;
+
+#[test]
+fn a_windows_path_has_the_same_parts() {
+    assert_eq!(parts("src/path.rs"), ["src", "path.rs"]);
+    assert_eq!(parts("src\\\\path.rs"), ["src", "path.rs"]);
+}
`,
  "docs/release-notes-1.2.0.md": `@@ -0,0 +1,5 @@
+# 1.2.0
+
+- Paths from Windows open on every computer.
+- The list keeps its place when you come back.
+- Long conversations open faster.
`,
  "src/holders.rs": `@@ -8,5 +8,6 @@
 pub fn folder(version: &str) -> PathBuf {
-    root().join("holders").join(version)
+    // One folder for each version, so an old one can be removed whole.
+    versions().join(version)
 }
`,
  "src/list.tsx": `@@ -21,4 +21,6 @@
 export function Row({ item }: { item: Item }) {
-  return <li>{item.title}</li>;
+  return (
+    <li>{item.title}<Children items={item.children} /></li>
+  );
 }
`,
  "tests/list.test.tsx": `@@ -0,0 +1,3 @@
+it("shows a row's children", () => {
+  expect(draw(parent).children).toHaveLength(2);
+});
`,
};

/** A card's row of a sample file, its counts those of its hunks. */
export function samplePrFile(path: string): { path: string; additions: number; deletions: number; generated: boolean } {
  const lines = patchLines(PR_HUNKS[path] ?? "");
  const count = (kind: "added" | "removed") => lines.filter((line) => line.kind === kind).length;
  return { path, additions: count("added"), deletions: count("removed"), generated: false };
}
