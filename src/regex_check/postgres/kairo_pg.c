/*
 * The entry point Kairo's Rust code calls for PostgreSQL's regex engine.
 *
 * The engine's INTERRUPT hook (the server's query cancel) checks a deadline
 * here; when it has passed it jumps back to the matching call, which then
 * reports a timeout. Its stack check measures from where that call entered.
 * One call at a time per thread (the Rust side also serialises them: the
 * engine's character-class cache is shared).
 */
#include <setjmp.h>
#include <time.h>

#include "regex/regcustom.h"

static _Thread_local jmp_buf kairo_jump;
static _Thread_local int kairo_armed = 0;
static _Thread_local double kairo_deadline = 0;
static _Thread_local unsigned kairo_ticks = 0;
static _Thread_local char *kairo_stack_base = NULL;

/* Stack the engine may use below the entry point (the thread gets more). */
#define KAIRO_STACK_LIMIT (4 * 1024 * 1024)

static double
now_seconds(void)
{
	struct timespec ts;

	clock_gettime(CLOCK_MONOTONIC, &ts);
	return ts.tv_sec + ts.tv_nsec / 1e9;
}

void
kairo_pg_interrupt(void)
{
	if (!kairo_armed || (++kairo_ticks & 1023) != 0)
		return;
	if (now_seconds() > kairo_deadline)
		longjmp(kairo_jump, 1);
}

int
kairo_pg_stack_too_deep(void)
{
	char		here;

	if (kairo_stack_base == NULL)
		return 0;
	return (kairo_stack_base - &here) > KAIRO_STACK_LIMIT;
}

/* Compile. Returns 0, or the engine's error code with its message in errbuf. */
int
kairo_pg_compile(const pg_wchar *pattern, size_t len, int flags, pg_regex_t **out,
				 size_t *nsub, char *errbuf, size_t errlen)
{
	char		base;
	pg_regex_t *re = malloc(sizeof(pg_regex_t));
	int			rc;

	if (re == NULL)
		return REG_ESPACE;
	kairo_stack_base = &base;
	rc = pg_regcomp(re, pattern, len, flags, InvalidOid);
	kairo_stack_base = NULL;
	if (rc != REG_OKAY)
	{
		pg_regerror(rc, re, errbuf, errlen);
		free(re);
		return rc;
	}
	*out = re;
	*nsub = re->re_nsub;
	return 0;
}

/*
 * Search from `start`. Returns 0 on a match (offsets in so_eo, 2 per group,
 * -1 for a group that took no part), 1 for no match, -2 when the deadline
 * passed, or the engine's error code (message in errbuf).
 */
int
kairo_pg_exec(pg_regex_t *re, const pg_wchar *text, size_t len, size_t start,
			  size_t nmatch, long *so_eo, double seconds, char *errbuf, size_t errlen)
{
	char		base;
	pg_regmatch_t *pm = malloc(sizeof(pg_regmatch_t) * nmatch);
	int			rc;
	size_t		i;

	if (pm == NULL)
		return REG_ESPACE;
	kairo_deadline = now_seconds() + seconds;
	kairo_ticks = 0;
	kairo_stack_base = &base;
	if (setjmp(kairo_jump) != 0)
	{
		/* The engine's own allocations for this search are lost: rare, and bounded. */
		kairo_armed = 0;
		kairo_stack_base = NULL;
		free(pm);
		return -2;
	}
	kairo_armed = 1;
	rc = pg_regexec(re, text, len, start, NULL, nmatch, pm, 0);
	kairo_armed = 0;
	kairo_stack_base = NULL;
	if (rc == REG_OKAY)
	{
		for (i = 0; i < nmatch; i++)
		{
			so_eo[2 * i] = pm[i].rm_so;
			so_eo[2 * i + 1] = pm[i].rm_eo;
		}
		free(pm);
		return 0;
	}
	free(pm);
	if (rc == REG_NOMATCH)
		return 1;
	pg_regerror(rc, re, errbuf, errlen);
	return rc;
}

void
kairo_pg_free(pg_regex_t *re)
{
	if (re != NULL)
	{
		pg_regfree(re);
		free(re);
	}
}
