// Kairo Regex Checker driver for .NET's System.Text.RegularExpressions.
// Run as a file-based program (.NET 10 or later): dotnet run driver.cs
// stdin: pattern NUL flags NUL replacement NUL has-replacement(0/1) NUL text (UTF-8)
// stdout: one JSON object. Offsets are UTF-16 units.
using System;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

static string Js(string? s)
{
    if (s == null) return "null";
    var b = new StringBuilder("\"");
    foreach (var c in s)
    {
        switch (c)
        {
            case '"': b.Append("\\\""); break;
            case '\\': b.Append("\\\\"); break;
            case '\n': b.Append("\\n"); break;
            case '\r': b.Append("\\r"); break;
            case '\t': b.Append("\\t"); break;
            default:
                if (c < 0x20) b.Append($"\\u{(int)c:x4}");
                else b.Append(c);
                break;
        }
    }
    return b.Append('"').ToString();
}

var input = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false)).ReadToEnd();
var p = input.Split('\0', 5);
string pat = p[0], fl = p.Length > 1 ? p[1] : "", rep = p.Length > 2 ? p[2] : "", has = p.Length > 3 ? p[3] : "0";
string text = p.Length > 4 ? p[4] : "";
string ver = ".NET " + Environment.Version;
var opts = RegexOptions.None;
if (fl.Contains('i')) opts |= RegexOptions.IgnoreCase;
if (fl.Contains('m')) opts |= RegexOptions.Multiline;
if (fl.Contains('s')) opts |= RegexOptions.Singleline;
if (fl.Contains('x')) opts |= RegexOptions.IgnorePatternWhitespace;
Regex re;
try
{
    re = new Regex(pat, opts, TimeSpan.FromSeconds(2));
}
catch (RegexParseException e)
{
    Console.WriteLine("{\"ok\":false,\"kind\":\"rejected\",\"message\":" + Js(e.Message) + ",\"at\":" + e.Offset + ",\"version\":" + Js(ver) + "}");
    return;
}
catch (ArgumentException e)
{
    Console.WriteLine("{\"ok\":false,\"kind\":\"rejected\",\"message\":" + Js(e.Message) + ",\"at\":null,\"version\":" + Js(ver) + "}");
    return;
}

var numbers = re.GetGroupNumbers();
int groups = numbers.Length - 1;
var names = new StringBuilder("[");
foreach (var n in numbers)
{
    if (names.Length > 1) names.Append(',');
    var name = re.GroupNameFromNumber(n);
    names.Append(name == n.ToString() ? "null" : Js(name));
}
names.Append(']');

var ms = new StringBuilder("[");
int total = 0;
bool more = false;
try
{
    for (var m = re.Match(text); m.Success; m = m.NextMatch())
    {
        total++;
        if (total <= 1000)
        {
            if (total > 1) ms.Append(',');
            ms.Append('[').Append(m.Index).Append(',').Append(m.Index + m.Length).Append(",[");
            for (int k = 1; k < numbers.Length; k++)
            {
                if (k > 1) ms.Append(',');
                var g = m.Groups[numbers[k]];
                if (!g.Success) ms.Append("null");
                else ms.Append('[').Append(g.Index).Append(',').Append(g.Index + g.Length).Append(']');
            }
            ms.Append("]]");
        }
        if (total >= 100000) { more = true; break; }
    }
}
catch (RegexMatchTimeoutException)
{
    Console.WriteLine("{\"ok\":false,\"kind\":\"stopped\",\"message\":\"match timeout (2 s) exceeded\",\"at\":null,\"version\":" + Js(ver) + "}");
    return;
}
ms.Append(']');
string? replaced = null, repErr = null;
if (has == "1")
{
    try { replaced = re.Replace(text, rep); } catch (Exception e) { repErr = e.Message; }
}
Console.WriteLine("{\"ok\":true,\"version\":" + Js(ver) + ",\"names\":" + names + ",\"matches\":" + ms + ",\"total\":" + total
    + ",\"more\":" + (more ? "true" : "false") + ",\"replaced\":" + Js(replaced)
    + (repErr != null ? ",\"replaceError\":" + Js(repErr) : "") + "}");
