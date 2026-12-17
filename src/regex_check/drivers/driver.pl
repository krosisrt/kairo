# Kairo Regex Checker driver for Perl. Core Perl only (no JSON module needed).
# stdin: pattern NUL flags NUL replacement NUL has-replacement(0/1) NUL text (UTF-8)
# stdout: one JSON object. Offsets are code points.
use strict;
use warnings;
use feature 'unicode_strings';
no warnings 'uninitialized';

binmode STDIN;
binmode STDOUT;
my $in = do { local $/; <STDIN> };
utf8::decode($in);
my ($pat, $fl, $rep, $hasrep, $text) = split /\0/, $in, 5;
$text = '' unless defined $text;

sub js {
    my $s = shift;
    return 'null' unless defined $s;
    $s =~ s/(["\\])/\\$1/g;
    $s =~ s/\n/\\n/g;
    $s =~ s/\r/\\r/g;
    $s =~ s/\t/\\t/g;
    $s =~ s/([\x00-\x1f])/sprintf('\\u%04x', ord $1)/ge;
    utf8::encode($s);
    return "\"$s\"";
}

my $ver = sprintf('Perl %vd', $^V);
my $mods = join '', grep { index($fl, $_) >= 0 } qw(i m s x);
my $re = eval { my $p = $mods ? "(?$mods)$pat" : $pat; qr/$p/ };
if (!defined $re) {
    my $e = $@;
    $e =~ s/ at \(eval.*//s;
    $e =~ s/ at \S+ line \d+.*//s;
    $e =~ s/\s+$//;
    print '{"ok":false,"kind":"rejected","message":', js($e), ',"at":null,"version":', js($ver), "}\n";
    exit 0;
}

# How many groups: our own empty group, then the pattern made optional.
my @c = ('' =~ /()(?:|$re)/);
my $ngroups = @c - 1;

my (@ms, $total, $more);
$total = 0;
while ($text =~ /$re/g) {
    $total++;
    if (@ms < 1000) {
        my @g;
        for my $i (1 .. $ngroups) {
            push @g, defined $-[$i] ? "[$-[$i],$+[$i]]" : 'null';
        }
        push @ms, "[$-[0],$+[0],[" . join(',', @g) . ']]';
    }
    if ($total >= 100000) { $more = 1; last; }
}

my $replaced = 'null';
if ($hasrep eq '1') {
    # $1 ${1} $& $+{name} \1, expanded here rather than by eval.
    my $out = '';
    my $last = 0;
    while ($text =~ /$re/g) {
        my ($s, $e) = ($-[0], $+[0]);
        my %named = index($rep, '$+{') >= 0 ? %+ : ();
        my @grp = map { defined $-[$_] ? substr($text, $-[$_], $+[$_] - $-[$_]) : '' } 0 .. $ngroups;
        my $r = $rep;
        $r =~ s{\$\{(\d+)\}|\$(\d+)|\\(\d)|\$&|\$\+\{(\w+)\}}{
            defined $1 ? $grp[$1] : defined $2 ? $grp[$2] : defined $3 ? $grp[$3] : defined $4 ? ($named{$4} // '') : $grp[0]
        }ge;
        $out .= substr($text, $last, $s - $last) . $r;
        $last = $e;
    }
    $out .= substr($text, $last);
    $replaced = js($out);
}

print '{"ok":true,"version":', js($ver), ',"names":null,"matches":[', join(',', @ms), '],"total":', $total,
    ',"more":', ($more ? 'true' : 'false'), ',"replaced":', $replaced, "}\n";
