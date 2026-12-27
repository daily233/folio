import { customPinyin, pinyin, polyphonic } from "pinyin-pro";

customPinyin({ "重命名": "chóng mìng míng" });
const options = { type: "array", toneType: "none" } as const;
const compact = (value: string) => value.replace(/[^\p{L}\p{N}]/gu, "");

// Numbered filenames and paths often share the same Chinese phrases.
const phrases = new Map<string, { full: string; initials: string[] }>();
function phraseIndex(text: string) {
  let entry = phrases.get(text);
  if (!entry) {
    entry = {
      full: pinyin(text, options).join(""),
      initials: polyphonic(text, options).map(words => words.map(word => word[0]).join("")),
    };
    if (phrases.size >= 4096) phrases.delete(phrases.keys().next().value!);
    phrases.set(text, entry);
  }
  return entry;
}

function createIndex(rawLower: string) {
  const initials: string[] = [];
  let full = "";
  if (!/\p{Script=Han}/u.test(rawLower)) {
    return { rawLower, full: compact(rawLower), initials };
  }
  for (const part of rawLower.split(/(\p{Script=Han}+)/u)) {
    if (!part) continue;
    if (/\p{Script=Han}/u.test(part)) {
      const phrase = phraseIndex(part);
      full += phrase.full;
      for (const initial of phrase.initials) initials.push(initial);
    } else {
      const literal = compact(part);
      full += literal;
      for (const char of literal) initials.push(char);
    }
  }
  return { rawLower, full, initials };
}

const cache = new Map<string, ReturnType<typeof createIndex>>();
function index(text: string) {
  let entry = cache.get(text);
  if (!entry) {
    entry = createIndex(text.toLowerCase());
    if (cache.size >= 50000) cache.delete(cache.keys().next().value!);
    cache.set(text, entry);
  }
  return entry;
}

// Each position holds possible initials. Never enumerate pronunciation combinations.
function matchesInitials(positions: string[], term: string) {
  outer: for (let i = 0; i <= positions.length - term.length; i++) {
    for (let j = 0; j < term.length; j++) {
      if (!positions[i + j].includes(term[j])) continue outer;
    }
    return true;
  }
  return false;
}

export function matchesPinyinFields(fields: readonly string[], query: string): boolean {
  const normalized = query.trim().toLowerCase();
  if (!normalized) return true;
  return normalized.split(/\s+/).every(term => fields.some(field => {
    const { rawLower, full, initials } = index(field);
    return rawLower.includes(term) || full.includes(term) || matchesInitials(initials, term);
  }));
}

export function matchesPinyinText(text: string, query: string): boolean {
  return matchesPinyinFields([text], query);
}
