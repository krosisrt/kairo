import { describe, expect, it } from 'vitest';
import { defaultCtx, type Ctx, type Output } from './types';
import { base64Alphabet, fromBase64, hexDump, humanBytes, toBase64, utf8Bytes, utf8Text } from './bytes';
import { duration, formatEpoch, isoLocal, isoUtc, parseDate, parseEpoch, relative, rfc2822 } from './time';
import { formatIPv6, parseCidr4, parseIPv6, scope4 } from './net';
import { parseColor, toHexColor, toHslString, toRgbString } from './color';
import { parseUuid, uuidV4, uuidV7 } from './uuid';
import { digestHex, hashShape } from './hash';
import { describeCron, nextRuns, parseCron } from './cron';
import { parseNumber, unixMode } from './number';
import { INSPECTORS, inspectAt, inspectSelection, decodeJwt } from './inspectors';
import { TOOLS, extract, listTools, runTool, toolById } from './tools';
import { jsonTable } from '../table/json';
import { csvToObjects, objectsToRows, parseCsv, rowsToMarkdown, sniffDelimiter, toCsv } from './csv';
import { DEFAULT_PASSWORD, password, passwordBits, passphrase, token, wordlist, now } from './generate';
import { editsForAll, jsonAware, positionInDoc } from './apply';
import { queryJson } from './jsonpath';
import { testRegex } from './regex';
import { parseExact, stringifyExact } from './exactJson';

/** 2026-11-13 11:00:00 UTC (15:00 at UTC+4). */
const NOW = Date.UTC(2026, 10, 13, 11, 0, 0);
const ctx = (over: Partial<Ctx> = {}): Ctx => defaultCtx({ now: NOW, tz: 'Asia/Tbilisi', tabSize: 2, ...over });

const JWT =
  'eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiI0ODIxIiwicm9sZSI6ImFkbWluIiwiaWF0IjoxNzk0NTY2NTI3LCJleHAiOjE3OTQ1NzAxMjd9.Rk2vQ0pN8sJt3c1xE9w4lZfQm5u6yH2aB7dK0gTqUoE';

function textOf(o: Output): string {
  if (o.type !== 'text') throw new Error(`expected text, got ${o.type}: ${o.type === 'error' ? o.message : ''}`);
  return o.text;
}
async function run(id: string, input: string, c = ctx()): Promise<Output> {
  const t = toolById(id);
  if (!t) throw new Error(`no tool ${id}`);
  return runTool(t, input, c);
}

describe('bytes', () => {
  it('round-trips Base64 in both alphabets', () => {
    const b = utf8Bytes('deploy:Tr0ub4dor&3 ✓');
    expect(utf8Text(fromBase64(toBase64(b))!)).toBe('deploy:Tr0ub4dor&3 ✓');
    expect(utf8Text(fromBase64(toBase64(b, true))!)).toBe('deploy:Tr0ub4dor&3 ✓');
    expect(toBase64(utf8Bytes('deploy:Tr0ub4dor&3'))).toBe('ZGVwbG95OlRyMHViNGRvciYz');
  });
  it('tells the alphabets apart and rejects mixtures', () => {
    expect(base64Alphabet('ab+/')).toBe('standard');
    expect(base64Alphabet('ab-_')).toBe('url');
    expect(base64Alphabet('ab+_')).toBeNull();
    expect(base64Alphabet('abcde')).toBeNull();
    expect(fromBase64('not base64!')).toBeNull();
  });
  it('dumps hex with offsets and ASCII', () => {
    expect(hexDump(utf8Bytes('Hi!\n'))).toBe('00000000  48 69 21 0a' + ' '.repeat(36) + '  Hi!.');
  });
  it('sizes bytes in binary units', () => {
    expect(humanBytes(1482211)).toBe('1.41 MiB');
    expect(humanBytes(512)).toBe('512 B');
  });
});

describe('time', () => {
  it('reads Unix time by its number of digits', () => {
    expect(parseEpoch('1794566527')).toEqual({ ms: 1794566527000, unit: 's', sub: '' });
    expect(parseEpoch('1794566588000')?.unit).toBe('ms');
    expect(parseEpoch('1794566527123456')).toEqual({ ms: 1794566527123, unit: 'µs', sub: '456' });
    expect(parseEpoch('1794566527123456789')?.unit).toBe('ns');
    expect(parseEpoch('1794566527.25')?.ms).toBe(1794566527250);
  });
  it('does not call small or far-off numbers a time', () => {
    expect(parseEpoch('3600')).toBeNull();
    expect(parseEpoch('9999999999999')).toBeNull(); // year 2286
    expect(parseEpoch('123456789')).toBeNull(); // 1973
  });
  it('writes epochs back in their unit', () => {
    expect(formatEpoch(1794566527000, 's')).toBe('1794566527');
    expect(formatEpoch(1794566527250, 's')).toBe('1794566527.250');
    expect(formatEpoch(1794566527123, 'µs', '456')).toBe('1794566527123456');
  });
  it('formats in UTC, in a zone and as RFC 2822', () => {
    const ms = 1794566527000;
    expect(isoUtc(ms)).toBe('2026-11-13T10:42:07Z');
    expect(isoLocal(ms, 'Asia/Tbilisi')).toBe('2026-11-13T14:42:07+04:00');
    expect(rfc2822(ms)).toBe('Fri, 13 Nov 2026 10:42:07 +0000');
  });
  it('parses ISO 8601 with and without a zone', () => {
    expect(parseDate('2026-11-13T10:42:07Z', 'Asia/Tbilisi')).toEqual({ ms: 1794566527000, zoned: true, format: 'iso' });
    expect(parseDate('2026-11-13T14:42:07+04:00', 'UTC')?.ms).toBe(1794566527000);
    // No zone: read in the context's zone.
    expect(parseDate('2026-11-13 14:42:07', 'Asia/Tbilisi')).toEqual({ ms: 1794566527000, zoned: false, format: 'iso' });
    expect(parseDate('2026-11-13T10:42:07.5Z', 'UTC')?.ms).toBe(1794566527500);
    expect(parseDate('2026-13-01', 'UTC')).toBeNull();
  });
  it('parses RFC 2822 and web-server log dates', () => {
    expect(parseDate('Fri, 13 Nov 2026 10:42:07 +0000', 'UTC')?.ms).toBe(1794566527000);
    expect(parseDate('13/Nov/2026:14:42:07 +0400', 'UTC')?.ms).toBe(1794566527000);
  });
  it('says how long ago', () => {
    expect(relative(NOW - 18 * 60_000, NOW)).toBe('18 minutes ago');
    expect(relative(NOW + 42 * 60_000, NOW)).toBe('in 42 minutes');
    expect(relative(NOW, NOW)).toBe('just now');
  });
  it('writes durations short', () => {
    expect(duration(1840)).toBe('1.84 s');
    expect(duration(30_000)).toBe('30 s');
    expect(duration(7_500_000)).toBe('2 h 5 min');
  });
});

describe('networks', () => {
  it('works out a CIDR range', () => {
    const r = parseCidr4('10.0.0.0/22')!;
    expect(r.hosts).toBe(1022);
    expect(r.broadcast).toBe(parseCidr4('10.0.3.255')!.addr);
    expect(scope4(r.addr)).toMatch(/private/);
    expect(parseCidr4('256.1.1.1')).toBeNull();
  });
  it('parses IPv6 in its shorthand forms', () => {
    expect(formatIPv6(parseIPv6('2001:0db8:0000:0000:0000:0000:0000:0001')!.groups)).toBe('2001:db8::1');
    expect(parseIPv6('::1')!.groups).toEqual([0, 0, 0, 0, 0, 0, 0, 1]);
    expect(parseIPv6('::ffff:10.0.0.56')!.groups.slice(5)).toEqual([0xffff, 0x0a00, 0x0038]);
    expect(parseIPv6('fe80::1%en0')!.zone).toBe('en0');
    expect(parseIPv6('10:42:07')).toBeNull();
    expect(parseIPv6('1::2::3')).toBeNull();
  });
});

describe('colours', () => {
  it('reads hex, rgb() and hsl()', () => {
    expect(parseColor('#0a84ff')).toEqual({ r: 10, g: 132, b: 255, a: 1 });
    expect(parseColor('#fff')).toEqual({ r: 255, g: 255, b: 255, a: 1 });
    expect(parseColor('rgb(10 132 255 / 50%)')).toEqual({ r: 10, g: 132, b: 255, a: 0.5 });
    expect(toHexColor(parseColor('hsl(0, 100%, 50%)')!)).toBe('#ff0000');
  });
  it('writes the other forms', () => {
    const c = parseColor('#0a84ff')!;
    expect(toRgbString(c)).toBe('rgb(10, 132, 255)');
    expect(toHslString(c)).toBe('hsl(210, 100%, 52%)');
  });
});

describe('UUIDs', () => {
  it('reads version, variant and time', () => {
    const v1 = parseUuid('c232ab00-9414-11ec-b3c8-9f6bdeced846')!;
    expect(v1.version).toBe(1);
    expect(isoUtc(v1.time!)).toBe('2022-02-22T19:22:22Z');
    const v7 = uuidV7(1794566527112);
    expect(parseUuid(v7)).toMatchObject({ version: 7, variant: 'RFC 9562', time: 1794566527112 });
    expect(parseUuid(uuidV4())).toMatchObject({ version: 4, variant: 'RFC 9562' });
    expect(parseUuid('00000000-0000-0000-0000-000000000000')?.nil).toBe(true);
  });
});

describe('hashes', () => {
  it('computes MD5 and SHA digests', async () => {
    expect(await digestHex('MD5', '')).toBe('d41d8cd98f00b204e9800998ecf8427e');
    expect(await digestHex('MD5', 'abc')).toBe('900150983cd24fb0d6963f7d28e17f72');
    expect(await digestHex('MD5', 'x'.repeat(1000))).toHaveLength(32);
    expect(await digestHex('SHA-256', 'abc')).toBe('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
  });
  it('guesses an algorithm from the length', () => {
    expect(hashShape('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')).toBe('SHA-256');
    expect(hashShape('abc')).toBeNull();
  });
});

describe('cron', () => {
  it('describes schedules in words', () => {
    expect(describeCron(parseCron('*/15 * * * *')!)).toBe('Every 15 minutes');
    expect(describeCron(parseCron('30 2 * * 1-5')!)).toBe('At 02:30, on Monday–Friday');
    expect(describeCron(parseCron('@daily')!)).toBe('At 00:00');
    expect(describeCron(parseCron('0 9 1 JAN,JUL *')!)).toBe('At 09:00, on day 1 of the month, in January and July');
    expect(parseCron('61 * * * *')).toBeNull();
    expect(parseCron('* * *')).toBeNull();
  });
  it('lists the next runs', () => {
    const runs = nextRuns(parseCron('30 2 * * 1-5')!, NOW, 'UTC', 3);
    expect(runs.map(isoUtc)).toEqual(['2026-11-16T02:30:00Z', '2026-11-17T02:30:00Z', '2026-11-18T02:30:00Z']);
  });
});

describe('numbers', () => {
  it('reads units', () => {
    expect(parseNumber('1840ms')).toMatchObject({ kind: 'duration', value: 1840 });
    expect(parseNumber('1.5 GiB')).toMatchObject({ kind: 'size' });
    expect(parseNumber('0xff')?.int).toBe(255n);
    expect(parseNumber('12 apples')).toBeNull();
  });
  it('spells Unix modes', () => {
    expect(unixMode('0755')).toBe('rwxr-xr-x');
    expect(unixMode('644')).toBe('rw-r--r--');
    expect(unixMode('4755')).toBe('rwsr-xr-x');
    expect(unixMode('1777')).toBe('rwxrwxrwt');
    expect(unixMode('789')).toBeNull();
  });
});

describe('inspecting the value under the cursor', () => {
  const line = '2026-11-13 10:42:07.112 INFO auth session created_at=1794566527 ttl=3600 token=' + JWT + ' at https://example.com/a?x=1).';

  it('finds the epoch at the cursor', () => {
    const col = line.indexOf('1794566527') + 3;
    const found = inspectAt(line, col, ctx());
    expect(found[0].card.id).toBe('epoch');
    expect(found[0].text).toBe('1794566527');
    const facts = found[0].card.sections[0].facts;
    expect(facts.find((f) => f.label === 'UTC')?.value).toBe('2026-11-13 10:42:07');
    expect(facts.find((f) => f.label.startsWith('Local'))?.value).toBe('2026-11-13 14:42:07');
    expect(facts.find((f) => f.label === 'Relative')?.value).toBe('17 minutes ago'); // 17 min 53 s
    // The number inspector also recognises it, as a second choice.
    expect(found.map((f) => f.card.id)).toContain('number');
  });

  it('takes a whole JWT from a click anywhere in it', () => {
    const found = inspectAt(line, line.indexOf(JWT) + 60, ctx());
    expect(found[0].card.id).toBe('jwt');
    expect(found[0].text).toBe(JWT);
    expect(found[0].card.badges.map((b) => b.text)).toContain('expires in 42 minutes');
    expect(found[0].card.warning).toBe('Signature not checked');
  });

  it('leaves trailing punctuation off a URL', () => {
    const found = inspectAt(line, line.indexOf('example.com'), ctx());
    expect(found[0].card.id).toBe('url');
    expect(found[0].text).toBe('https://example.com/a?x=1');
  });

  it('reads a date with a space in it', () => {
    const found = inspectAt(line, 12, ctx());
    expect(found[0].card.id).toBe('date');
    expect(found[0].text).toBe('2026-11-13 10:42:07.112');
  });

  it('inspects a selection as a whole, quotes aside', () => {
    expect(inspectSelection('"ZGVwbG95OlRyMHViNGRvciYz"', ctx())[0].id).toBe('base64');
    expect(inspectSelection('10.0.0.0/22', ctx())[0].title).toBe('IPv4 range');
    expect(inspectSelection('#0a84ff', ctx())[0].id).toBe('color');
    expect(inspectSelection('*/5 * * * *', ctx())[0].id).toBe('cron');
  });

  it('does not take ordinary words or code for encoded data', () => {
    expect(inspectSelection('username', ctx()).map((c) => c.id)).not.toContain('base64');
    expect(inspectSelection('std::', ctx()).map((c) => c.id)).not.toContain('ipv6');
    expect(inspectSelection('10:42:07', ctx()).map((c) => c.id)).not.toContain('ipv6');
  });

  it('every inspector has a global pattern', () => {
    for (const i of INSPECTORS) expect(i.pattern.flags).toContain('g');
  });

  it('decodes a JWT', () => {
    expect(decodeJwt(JWT)?.payload).toEqual({ sub: '4821', role: 'admin', iat: 1794566527, exp: 1794570127 });
    expect(decodeJwt('a.b.c')).toBeNull();
  });
});

describe('transform tools', () => {
  it('formats and minifies JSON, pointing at errors', async () => {
    expect(textOf(await run('json.format', '{"a":1,"b":[1,2]}'))).toBe('{\n  "a": 1,\n  "b": [\n    1,\n    2\n  ]\n}');
    expect(textOf(await run('json.minify', '{\n  "a": 1\n}'))).toBe('{"a":1}');
    const bad = await run('json.format', '{\n  "a": 1,\n}');
    expect(bad.type).toBe('error');
    expect(bad.type === 'error' && bad.message).toMatch(/line 3, column 1/);
  });
  it('validates JSON in any text, saying where it fails', async () => {
    expect(await run('json.validate', '{"a": [1, 2, {"b": null}]}')).toEqual({ type: 'check', ok: true, message: 'Valid JSON' });
    expect(await run('json.validate', '  [1, 2]\n')).toMatchObject({ ok: true });
    const bad = await run('json.validate', '{\n  "a": 1,\n  "b": tru\n}');
    expect(bad).toMatchObject({ type: 'check', ok: false, at: { line: 3, col: 8 } });
    expect(await run('json.validate', '{\n  "a": 1,\n}')).toMatchObject({ ok: false, at: { line: 3, col: 1 } });
    expect(await run('json.validate', 'hello')).toMatchObject({ ok: false, at: { line: 1, col: 1 } });
  });
  it('offers Validate JSON for any text, whatever the file, and on the whole document', () => {
    const t = toolById('json.validate')!;
    expect(t.wholeDoc).toBe(true);
    expect(t.applies('port = 8080', ctx({ fileName: 'app.conf' }))).toBe(true);
    expect(t.applies('   \n', ctx())).toBe(false);
    expect(t.detects?.('{"a":1}', ctx({ fileName: 'notes.txt' }))).toBe(true);
    expect(t.detects?.('port = 8080', ctx())).toBe(false);
  });
  it('places an error found in a selection in the document', () => {
    const doc = 'log line one\npayload: {\n  "a": 1,\n  "b": tru\n}\nlast';
    const from = doc.indexOf('{');
    // Line 3 of the selection is line 4 of the document; its columns are the document's.
    expect(positionInDoc(doc, from, { line: 3, col: 8 })).toEqual({ line: 4, col: 8 });
    // On the selection's first line the column is counted from the line's start.
    expect(positionInDoc(doc, from, { line: 1, col: 1 })).toEqual({ line: 2, col: 10 });
    expect(positionInDoc('{"a": tru}', 0, { line: 1, col: 7 })).toEqual({ line: 1, col: 7 });
    expect(positionInDoc('a\nb\n{', 4, { line: 1, col: 1 })).toEqual({ line: 3, col: 1 });
  });
  it('escapes and unescapes JSON strings', async () => {
    expect(textOf(await run('json.escape', 'say "hi"\n'))).toBe('"say \\"hi\\"\\n"');
    expect(textOf(await run('json.unescape', '"say \\"hi\\"\\n"'))).toBe('say "hi"\n');
    expect(textOf(await run('json.unescape', 'a\\tb'))).toBe('a\tb');
  });
  it('changes the spaces of JSON and nothing else (fault 34)', async () => {
    const exact = '{"id":12345678901234567890,"size":1.0,"small":1e-7,"twice":1,"twice":2,"10":0,"2":0,"s":"\\u00e9\\/","none":{},"list":[]}';
    const pretty = textOf(await run('json.format', exact));
    expect(pretty).toBe('{\n  "id": 12345678901234567890,\n  "size": 1.0,\n  "small": 1e-7,\n  "twice": 1,\n  "twice": 2,\n  "10": 0,\n  "2": 0,\n  "s": "\\u00e9\\/",\n  "none": {},\n  "list": []\n}');
    expect(textOf(await run('json.minify', pretty))).toBe(exact);
    expect(textOf(await run('json.sortKeys', '{"b":1.0,"a":12345678901234567890,"b":[{"d":1,"c":2}]}'))).toBe('{"a":12345678901234567890,"b":1.0,"b":[{"c":2,"d":1}]}');
    // Deeper than a stack goes.
    const deep = '['.repeat(5000) + ']'.repeat(5000);
    expect(textOf(await run('json.minify', deep))).toBe(deep);
  });

  it('sorts JSON keys deeply', async () => {
    expect(textOf(await run('json.sortKeys', '{"b":1,"a":{"d":1,"c":2}}'))).toBe('{"a":{"c":2,"d":1},"b":1}');
  });
  it('encodes and decodes', async () => {
    expect(textOf(await run('base64.decode', 'ZGVwbG95OlRyMHViNGRvciYz'))).toBe('deploy:Tr0ub4dor&3');
    expect(textOf(await run('url.decode', 'q=late%20delivery+now'))).toBe('q=late delivery now');
    expect(textOf(await run('url.encode', 'a b&c'))).toBe('a%20b%26c');
    expect(textOf(await run('html.encode', '<a href="x">'))).toBe('&lt;a href=&quot;x&quot;&gt;');
    expect(textOf(await run('html.decode', '&lt;b&gt; &amp; &#x41;&#66; &hellip;'))).toBe('<b> & AB …');
    expect((await run('base64.decode', toBase64(new Uint8Array([0xff, 0xfe, 0x00, 0x80])))).type).toBe('error');
  });
  it('converts between epochs and ISO dates', async () => {
    expect(textOf(await run('time.toIso', '1794566527'))).toBe('2026-11-13T10:42:07Z');
    expect(textOf(await run('time.toIso', '1794566588123'))).toBe('2026-11-13T10:43:08.123Z');
    expect(textOf(await run('time.toIsoLocal', '1794566527'))).toBe('2026-11-13T14:42:07+04:00');
    expect(textOf(await run('time.toEpoch', '2026-11-13T10:42:07Z'))).toBe('1794566527');
    expect(textOf(await run('time.toEpoch', '2026-11-13T10:42:07.250Z'))).toBe('1794566527250');
  });
  it('changes case per line', async () => {
    expect(textOf(await run('case.snake', 'parseHTTPResponse'))).toBe('parse_http_response');
    expect(textOf(await run('case.camel', 'user-id\n  max_retry_count'))).toBe('userId\n  maxRetryCount');
    expect(textOf(await run('case.constant', 'apiKey'))).toBe('API_KEY');
    expect(textOf(await run('case.kebab', 'Hello World'))).toBe('hello-world');
    expect(textOf(await run('case.pascal', 'order_line_item'))).toBe('OrderLineItem');
  });
  it('works on lines, keeping a final newline', async () => {
    expect(textOf(await run('lines.sort', 'b10\nb2\na\n'))).toBe('a\nb2\nb10\n');
    expect(textOf(await run('lines.unique', 'x\ny\nx\n'))).toBe('x\ny\n');
    expect(textOf(await run('lines.reverse', '1\n2\n3'))).toBe('3\n2\n1');
    expect(textOf(await run('lines.dropEmpty', 'a\n\n \nb'))).toBe('a\nb');
    const shuffled = textOf(await run('lines.shuffle', '1\n2\n3\n4\n5'));
    expect(shuffled.split('\n').sort()).toEqual(['1', '2', '3', '4', '5']);
  });
  it('hashes into a card', async () => {
    const out = await run('hash.sha256', 'abc');
    expect(out.type).toBe('card');
    if (out.type === 'card') expect(out.card.sections[0].facts[0].value).toBe('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
  });
  it('lists detected tools first-class and disables the rest', () => {
    const listed = listTools('ZGVwbG95OlRyMHViNGRvciYz', ctx(), ['Encode', 'JSON']);
    expect(listed.find((l) => l.tool.id === 'base64.decode')).toMatchObject({ enabled: true, detected: true });
    expect(listed.find((l) => l.tool.id === 'json.format')?.enabled).toBe(false);
  });
  it('has unique ids', () => {
    expect(new Set(TOOLS.map((t) => t.id)).size).toBe(TOOLS.length);
  });
});

describe('convert tools', () => {
  it('turns JSON into YAML and back', async () => {
    const y = await run('convert.jsonToYaml', '{"service":"orders","db":{"host":"10.0.0.56","pool":20},"features":["audit","retry"]}', ctx({ fileName: 'config.json' }));
    expect(y.type).toBe('doc');
    if (y.type !== 'doc') return;
    expect(y.doc.name).toBe('config.yaml');
    expect(y.doc.text).toBe('service: orders\ndb:\n  host: 10.0.0.56\n  pool: 20\nfeatures:\n  - audit\n  - retry\n');
    const j = await run('convert.yamlToJson', y.doc.text, ctx({ fileName: 'config.yaml' }));
    expect(j.type === 'doc' && JSON.parse(j.doc.text)).toEqual({ service: 'orders', db: { host: '10.0.0.56', pool: 20 }, features: ['audit', 'retry'] });
  });
  it('reads CSV with quotes and converts it', () => {
    const csv = 'name,qty,note\n"Smith, J",3,"said ""hi"""\nLee,007,\n';
    expect(parseCsv(csv)).toEqual([['name', 'qty', 'note'], ['Smith, J', '3', 'said "hi"'], ['Lee', '007', '']]);
    expect(csvToObjects(csv)).toEqual([{ name: 'Smith, J', qty: 3, note: 'said "hi"' }, { name: 'Lee', qty: '007', note: null }]);
    expect(sniffDelimiter('a\tb\n1\t2\n')).toBe('\t');
    expect(rowsToMarkdown([['a', 'b'], ['1', 'x|y']])).toBe('| a | b |\n| --- | --- |\n| 1 | x\\|y |\n');
  });
  it('flattens JSON objects into CSV', () => {
    const rows = objectsToRows([{ id: 1, db: { host: 'h' } }, { id: 2, tags: ['a'] }]);
    expect(rows).toEqual([['id', 'db.host', 'tags'], ['1', 'h', ''], ['2', '', '["a"]']]);
    expect(toCsv([['a', 'b,c']])).toBe('a,"b,c"\n');
  });
  it('extracts and counts matches with references', () => {
    const log = 'peer=10.0.0.56 ok\npeer=203.0.113.42 429\npeer=203.0.113.42 429\nversion 1.2.3.4.5\n';
    const ipv4 = INSPECTORS.find((i) => i.id === 'ipv4')!;
    const out = extract(ipv4, log, ctx({ fileName: 'gateway.log' }), { path: '/var/log/gateway.log' });
    expect(out.type).toBe('doc');
    if (out.type !== 'doc') return;
    expect(out.doc.text.split('\n')[0]).toMatch(/^2 {2}203\.0\.113\.42 +\/var\/log\/gateway\.log:2$/);
    expect(out.doc.text.split('\n')[1]).toMatch(/^1 {2}10\.0\.0\.56 +\/var\/log\/gateway\.log:1$/);
    expect(out.doc.note).toMatch(/^3 matches · 2 distinct/);
  });
});

describe('generators', () => {
  it('makes passwords with every chosen kind and no look-alikes', () => {
    for (let i = 0; i < 50; i++) {
      const p = password({ ...DEFAULT_PASSWORD, length: 12 });
      expect(p).toHaveLength(12);
      expect(p).toMatch(/[A-Z]/);
      expect(p).toMatch(/[a-z]/);
      expect(p).toMatch(/\d/);
      expect(p).not.toMatch(/[Il1O0o|`'"]/);
    }
    const safe = password({ ...DEFAULT_PASSWORD, shellSafe: true, length: 64 });
    expect(safe).toMatch(/^[A-Za-z0-9\-_.,:+=@%^]+$/);
    expect(passwordBits({ ...DEFAULT_PASSWORD, length: 24 })).toBeGreaterThan(140);
  });
  it('makes passphrases from the EFF list', () => {
    expect(wordlist()).toHaveLength(7776);
    expect(passphrase({ words: 6, separator: '-', capitalize: false, number: false }).split('-')).toHaveLength(6);
  });
  it('makes tokens and timestamps', () => {
    expect(token(32, 'hex')).toMatch(/^[0-9a-f]{64}$/);
    expect(token(32, 'base64url')).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(now('isoUtc', 1794566527112, 'UTC')).toBe('2026-11-13T10:42:07Z');
    expect(now('epoch', 1794566527112, 'UTC')).toBe('1794566527');
  });
});

describe('applying results', () => {
  it('keeps JSON valid when a value changes type', () => {
    const doc = '{"at": 1794566527, "s": "1794566527"}';
    const bare = doc.indexOf('1794566527');
    expect(jsonAware(doc, { from: bare, to: bare + 10, insert: '2026-11-13T10:42:07Z' }, { lang: 'json', fileName: 'a.json' }))
      .toEqual({ from: bare, to: bare + 10, insert: '"2026-11-13T10:42:07Z"' });
    const quoted = doc.lastIndexOf('1794566527');
    expect(jsonAware(doc, { from: quoted, to: quoted + 10, insert: '42' }, { lang: 'json', fileName: 'a.json' }))
      .toEqual({ from: quoted - 1, to: quoted + 11, insert: '42' });
    expect(jsonAware(doc, { from: bare, to: bare + 10, insert: 'x' }, { lang: null, fileName: 'a.log' }).insert).toBe('x');
  });
  it('makes the same change to every value (Do All)', async () => {
    const log = 'a=1794566527 b=1794566588000 c=42';
    const epoch = INSPECTORS.find((i) => i.id === 'epoch')!;
    const edits = await editsForAll(log, epoch, toolById('time.toIso')!, ctx());
    expect(edits.map((e) => e.insert)).toEqual(['2026-11-13T10:42:07Z', '2026-11-13T10:43:08Z']);
  });
});

describe('JSON path and regex', () => {
  const data = { items: [{ id: 1, tags: ['a'] }, { id: 2, tags: [] }, { id: 3 }], meta: { id: 'm' } };
  it('queries JSON', () => {
    expect(queryJson(data, '$.items[*].id')).toEqual([1, 2, 3]);
    expect(queryJson(data, 'items[-1]')).toEqual([{ id: 3 }]);
    expect(queryJson(data, '$..id')).toEqual([1, 2, 3, 'm']);
    expect(queryJson(data, "$['meta']['id']")).toEqual(['m']);
    expect(queryJson(data, '$.items[0:2].id')).toEqual([1, 2]);
    expect(() => queryJson(data, '$.items[?(@.id)]')).toThrow();
  });
  it('tests a regex with groups and line numbers', () => {
    const r = testRegex('(?<lvl>WARN|ERROR) (\\w+)', 'INFO a\nWARN db\nERROR api');
    expect(r.total).toBe(2);
    expect(r.matches[1]).toMatchObject({ line: 3, col: 0, text: 'ERROR api' });
    expect(r.matches[0].groups).toEqual([{ name: 'lvl', value: 'WARN' }]);
    expect(testRegex('(', 'x').error).toBeTruthy();
  });
});

describe('invisible characters', () => {
  it('finds and names them', async () => {
    const { findInvisibles, charName, cleanInvisibles, countLineEndings } = await import('./chars');
    const s = 'a\u200bb\u00a0c\n\ufeffd\u200b';
    expect(findInvisibles(s).map((f) => [charName(f.code).short, f.count, f.line, f.col])).toEqual([
      ['ZWSP', 2, 1, 2], ['NBSP', 1, 1, 4], ['BOM', 1, 2, 1],
    ]);
    expect(cleanInvisibles(s)).toBe('ab c\nd');
    expect(cleanInvisibles('tab\there')).toBe('tab\there');
    expect(countLineEndings('a\r\nb\nc\rd')).toEqual({ lf: 1, crlf: 1, cr: 1 });
  });
  it('reads line endings as written', async () => {
    const { lineEndings } = await import('../editor/invisibles');
    expect(lineEndings('a\r\nb\nc\rd')).toEqual(['CRLF', 'LF', 'CR']);
    expect(lineEndings('one line')).toEqual([]);
  });
  it('inspects a selection with hidden characters, and cleans it', async () => {
    const cards = inspectSelection('user\u200bname\u00a0x', ctx());
    const card = cards.find((c) => c.id === 'invisible')!;
    expect(card.badges[0].text).toBe('2 found');
    expect(card.sections[0].facts.map((f) => f.label)).toEqual(['U+200B', 'U+00A0']);
    expect(card.actions?.[0].text).toBe('username x');
    expect(textOf(await run('text.cleanInvisibles', 'a\u202eb'))).toBe('ab');
  });
  it('finds a zero-width space at the cursor', () => {
    const line = 'key=val\u200bue';
    expect(inspectAt(line, 7, ctx()).map((f) => f.card.id)).toContain('invisible');
  });
});

describe('numbers longer than JavaScript has', () => {
  const s = '[{"id":12345678901234567890,"p":0.12345678901234567890,"num":1.5,"big":9007199254740993,"a":{"id":-98765432109876543210}}]';
  it('keep their digits in YAML and CSV', async () => {
    const y = await run('convert.jsonToYaml', s, ctx({ fileName: 'a.json' }));
    const yaml = y.type === 'doc' ? y.doc.text : '';
    for (const line of ['id: 12345678901234567890\n', 'p: 0.12345678901234567890\n', 'num: 1.5\n', 'big: 9007199254740993\n', 'id: -98765432109876543210\n']) expect(yaml).toContain(line);
    const c = await run('convert.jsonToCsv', s, ctx({ fileName: 'a.json' }));
    expect(c.type === 'doc' ? c.doc.text : '').toBe('id,p,num,big,a.id\n12345678901234567890,0.12345678901234567890,1.5,9007199254740993,-98765432109876543210\n');
  });
  it('and from YAML and CSV, also as a key', async () => {
    const j = await run('convert.yamlToJson', 'id: 12345678901234567890\np: 0.12345678901234567890\n12345678901234567891: x\nh: 0x10\ns: "12345678901234567890"\n', ctx({ fileName: 'a.yaml' }));
    expect(j.type === 'doc' ? j.doc.text.replace(/\s+/g, '') : '').toBe('{"id":12345678901234567890,"p":0.12345678901234567890,"12345678901234567891":"x","h":16,"s":"12345678901234567890"}');
    const c = await run('convert.csvToJson', 'a,b\n0.12345678901234567890,1.50\n', ctx({ fileName: 'a.csv' }));
    expect(c.type === 'doc' ? c.doc.text.replace(/\s+/g, '') : '').toBe('[{"a":0.12345678901234567890,"b":1.5}]');
  });
  it('and in a table', () => {
    for (const lines of [false, true]) expect(JSON.stringify(jsonTable(lines ? '{"id":12345678901234567890}' : '[{"id":12345678901234567890}]', lines))).toContain('12345678901234567890');
  });
  it('and in a JSON path', () => {
    const { value } = parseExact(s);
    expect(stringifyExact(queryJson(value, '$..id'))).toBe('[12345678901234567890,-98765432109876543210]');
    expect(queryJson(value, '$[0].id.*')).toEqual([]);
  });
  it('a key that is there twice is said', async () => {
    const twice = '{"a":1,"b":{"a":2,"a":3}}';
    expect(parseExact(twice)).toEqual({ value: { a: 1, b: { a: 3 } }, twice: ['a'] });
    const y = await run('convert.jsonToYaml', twice, ctx({ fileName: 'a.json' }));
    expect(y.type === 'doc' ? y.doc.note : '').toMatch(/“a” is there twice.*last/);
  });
  it('the rest is read as JSON.parse reads it', () => {
    for (const j of ['{"__proto__":{"x":1},"s":"a\\n\\u00e9","e":[],"o":{},"t":true,"f":false,"z":null,"n":-0.5e3}', ' "x" ', '3']) expect(JSON.stringify(parseExact(j).value)).toBe(JSON.stringify(JSON.parse(j)));
  });
});
