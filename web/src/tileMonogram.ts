// The one rule for a device's short letters, kept apart from `devices.ts` so the phone, which draws them on its rows and its
// device list (mission-131), reads it without the desktop's device model.

/**
 * The letters a remote device's tile draws in place of a name: the first
 * letter of each of the first two words (`Mac mini` → `Mm`, `build-box` →
 * `Bb`), a one-word name's words being where a small letter meets a capital
 * (`MacBook` → `MB`), or the first letter alone for a one-word name with
 * none (`mini` → `M`), the first one capitalized. The name itself is the
 * tile's hint.
 */
export function tileMonogram(label: string): string {
  const words = label.normalize("NFC").split(/[\s._-]+/).filter(Boolean);
  const [first = "", second = ""] = words.length === 1 ? words[0]!.split(/(?<=\p{Ll})(?=\p{Lu})/u) : words;
  const initial = (word: string) => Array.from(word)[0] ?? "";
  return initial(first).toLocaleUpperCase() + initial(second);
}
