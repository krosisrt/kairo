/** The months as `{MMM}` writes them, in English whatever the system's language: a name sorts and reads the same on
 *  every machine. */
const MONTHS = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];

/** A new document's name from the setting's template (Settings › General). Without a dot in it, `.txt` is added. */
export function docName(template: string, now = new Date()): string {
  const two = (n: number) => String(n).padStart(2, '0');
  const [YYYY, MM, DD] = [String(now.getFullYear()), two(now.getMonth() + 1), two(now.getDate())];
  const [HH, mm, ss] = [two(now.getHours()), two(now.getMinutes()), two(now.getSeconds())];
  const parts: Record<string, string> = {
    YYYY, MM, DD, HH, mm, ss,
    MMM: MONTHS[now.getMonth()],
    ms: String(now.getMilliseconds()).padStart(3, '0').padEnd(6, '0'),
    ts: String(now.getTime()),
    // Older than the ones above, still read.
    date: `${YYYY}-${MM}-${DD}`,
    time: `${HH}${mm}${ss}`,
  };
  const name = (template || 'note_{YYYY}{MM}{DD}').replace(/\{([A-Za-z]+)\}/g, (whole, key: string) => (Object.hasOwn(parts, key) ? parts[key] : whole));
  return name.includes('.') ? name : `${name}.txt`;
}
