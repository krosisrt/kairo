/*
 * Kairo's regcustom.h for PostgreSQL's regex engine, used outside the server.
 *
 * Same definitions as PostgreSQL 18.7's src/include/regex/regcustom.h, with
 * the server pieces replaced: memory comes from malloc, query cancel becomes
 * a time limit (kairo_pg_interrupt jumps back to kairo_pg.c), and the stack
 * check measures from where kairo_pg.c entered the engine.
 */
#ifndef KAIRO_REGCUSTOM_H
#define KAIRO_REGCUSTOM_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>
#include <limits.h>
#include <wctype.h>

#include "mb/pg_wchar.h"

/* From PostgreSQL's c.h, as far as the regex engine uses them */
#define FLEXIBLE_ARRAY_MEMBER	/* empty */
#define Assert(x) ((void) 0)
#define AssertMacro(x) ((void) 0)
#define pg_attribute_unused() __attribute__((unused))
#define PG_USED_FOR_ASSERTS_ONLY pg_attribute_unused()
#define likely(x)	__builtin_expect((x) != 0, 1)
#define unlikely(x) __builtin_expect((x) != 0, 0)
#define Max(x, y)	((x) > (y) ? (x) : (y))
#define Min(x, y)	((x) < (y) ? (x) : (y))
#define StaticAssertDecl(condition, errmessage) _Static_assert(condition, errmessage)
#define StaticAssertStmt(condition, errmessage) do { _Static_assert(condition, errmessage); } while (0)
#define gettext_noop(x) (x)
typedef uint8_t uint8;
typedef int32_t int32;
typedef uint32_t uint32;
#define lengthof(array) (sizeof(array) / sizeof(((array)[0])))
#define pg_unreachable() abort()

/* Supplied by kairo_pg.c */
extern void kairo_pg_interrupt(void);
extern int	kairo_pg_stack_too_deep(void);

static inline bool
stack_is_too_deep(void)
{
	return kairo_pg_stack_too_deep() != 0;
}

static inline int
pg_char_and_wchar_strncmp(const char *s1, const pg_wchar *s2, size_t n)
{
	for (; n > 0; s1++, s2++, n--)
	{
		if ((pg_wchar) (unsigned char) *s1 != *s2)
			return (pg_wchar) (unsigned char) *s1 - *s2;
		if (*s1 == 0)
			return 0;
	}
	return 0;
}

/* overrides for regguts.h definitions, if any */
#define FUNCPTR(name, args) (*name) args
#define MALLOC(n)		malloc(n)
#define FREE(p)			free(VS(p))
#define REALLOC(p,n)	realloc(VS(p),(n))
#define MALLOC_ARRAY(type, n) ((type *) malloc(sizeof(type) * (n)))
#define REALLOC_ARRAY(p, type, n) ((type *) realloc((p), sizeof(type) * (n)))
#define INTERRUPT(re)	kairo_pg_interrupt()
#define assert(x)		Assert(x)

/* internal character type and related */
typedef pg_wchar chr;			/* the type itself */
typedef unsigned uchr;			/* unsigned type that will hold a chr */

#define CHR(c)	((unsigned char) (c))	/* turn char literal into chr literal */
#define DIGITVAL(c) ((c)-'0')	/* turn chr digit into its value */
#define CHRBITS 32				/* bits in a chr; must not use sizeof */
#define CHR_MIN 0x00000000		/* smallest and largest chr; the value */
#define CHR_MAX 0x7ffffffe		/* CHR_MAX-CHR_MIN+1 must fit in an int, and
								 * CHR_MAX+1 must fit in a chr variable */
#define CHR_IS_IN_RANGE(c)	((c) <= CHR_MAX)
#define MAX_SIMPLE_CHR	0x7FF	/* suitable value for Unicode */

/* functions operating on chr */
#define iscalnum(x) pg_wc_isalnum(x)
#define iscalpha(x) pg_wc_isalpha(x)
#define iscdigit(x) pg_wc_isdigit(x)
#define iscspace(x) pg_wc_isspace(x)

/* and pick up the standard header */
#include "regex.h"

#endif							/* KAIRO_REGCUSTOM_H */
