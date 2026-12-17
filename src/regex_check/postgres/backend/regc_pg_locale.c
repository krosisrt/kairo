/*-------------------------------------------------------------------------
 *
 * regc_pg_locale.c (Kairo's version)
 *	  ctype functions for the regex engine, outside the server.
 *
 * PostgreSQL's file picks behaviour from the collation (C, libc, ICU,
 * builtin). Here there is one: Unicode properties, as a UTF-8 database with
 * an ICU or builtin collation classifies characters. The properties come
 * from Rust (kairo_uc_is / kairo_uc_case in regex_check/postgres.rs).
 * pg_ctype_get_cache is PostgreSQL 18.7's, minus the per-locale key.
 *
 * This file is #included by regcomp.c; it's not meant to compile standalone.
 *-------------------------------------------------------------------------
 */

/* Which property kairo_uc_is tests */
#define KAIRO_UC_DIGIT	1
#define KAIRO_UC_ALPHA	2
#define KAIRO_UC_ALNUM	3
#define KAIRO_UC_UPPER	4
#define KAIRO_UC_LOWER	5
#define KAIRO_UC_GRAPH	6
#define KAIRO_UC_PRINT	7
#define KAIRO_UC_PUNCT	8
#define KAIRO_UC_SPACE	9

extern int	kairo_uc_is(pg_wchar c, int what);
extern pg_wchar kairo_uc_case(pg_wchar c, int upper);

void
pg_set_regex_collation(Oid collation)
{
	(void) collation;
}

static int
pg_wc_isdigit(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_DIGIT);
}

static int
pg_wc_isalpha(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_ALPHA);
}

static int
pg_wc_isalnum(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_ALNUM);
}

static int
pg_wc_isword(pg_wchar c)
{
	/* We define word characters as alnum class plus underscore */
	if (c == CHR('_'))
		return 1;
	return pg_wc_isalnum(c);
}

static int
pg_wc_isupper(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_UPPER);
}

static int
pg_wc_islower(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_LOWER);
}

static int
pg_wc_isgraph(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_GRAPH);
}

static int
pg_wc_isprint(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_PRINT);
}

static int
pg_wc_ispunct(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_PUNCT);
}

static int
pg_wc_isspace(pg_wchar c)
{
	return kairo_uc_is(c, KAIRO_UC_SPACE);
}

static pg_wchar
pg_wc_toupper(pg_wchar c)
{
	return kairo_uc_case(c, 1);
}

static pg_wchar
pg_wc_tolower(pg_wchar c)
{
	return kairo_uc_case(c, 0);
}


/*
 * These functions cache the results of probing for chr class membership.
 */

typedef int (*pg_wc_probefunc) (pg_wchar c);

typedef struct pg_ctype_cache
{
	pg_wc_probefunc probefunc;	/* pg_wc_isalpha or a sibling */
	struct cvec cv;				/* cache entry contents */
	struct pg_ctype_cache *next;	/* chain link */
} pg_ctype_cache;

static pg_ctype_cache *pg_ctype_cache_list = NULL;

/*
 * Add a chr or range to pcc->cv; return false if run out of memory
 */
static bool
store_match(pg_ctype_cache *pcc, pg_wchar chr1, int nchrs)
{
	chr		   *newchrs;

	if (nchrs > 1)
	{
		if (pcc->cv.nranges >= pcc->cv.rangespace)
		{
			pcc->cv.rangespace *= 2;
			newchrs = (chr *) realloc(pcc->cv.ranges,
									  pcc->cv.rangespace * sizeof(chr) * 2);
			if (newchrs == NULL)
				return false;
			pcc->cv.ranges = newchrs;
		}
		pcc->cv.ranges[pcc->cv.nranges * 2] = chr1;
		pcc->cv.ranges[pcc->cv.nranges * 2 + 1] = chr1 + nchrs - 1;
		pcc->cv.nranges++;
	}
	else
	{
		assert(nchrs == 1);
		if (pcc->cv.nchrs >= pcc->cv.chrspace)
		{
			pcc->cv.chrspace *= 2;
			newchrs = (chr *) realloc(pcc->cv.chrs,
									  pcc->cv.chrspace * sizeof(chr));
			if (newchrs == NULL)
				return false;
			pcc->cv.chrs = newchrs;
		}
		pcc->cv.chrs[pcc->cv.nchrs++] = chr1;
	}
	return true;
}

/*
 * Given a probe function (e.g., pg_wc_isalpha) get a struct cvec for all
 * chrs satisfying the probe function.  Return NULL if out of memory.
 *
 * Note that the result must not be freed or modified by caller.
 */
static struct cvec *
pg_ctype_get_cache(pg_wc_probefunc probefunc, int cclasscode)
{
	pg_ctype_cache *pcc;
	pg_wchar	max_chr;
	pg_wchar	cur_chr;
	int			nmatches;
	chr		   *newchrs;

	for (pcc = pg_ctype_cache_list; pcc != NULL; pcc = pcc->next)
	{
		if (pcc->probefunc == probefunc)
			return &pcc->cv;
	}

	pcc = (pg_ctype_cache *) malloc(sizeof(pg_ctype_cache));
	if (pcc == NULL)
		return NULL;
	pcc->probefunc = probefunc;
	pcc->cv.nchrs = 0;
	pcc->cv.chrspace = 128;
	pcc->cv.chrs = (chr *) malloc(pcc->cv.chrspace * sizeof(chr));
	pcc->cv.nranges = 0;
	pcc->cv.rangespace = 64;
	pcc->cv.ranges = (chr *) malloc(pcc->cv.rangespace * sizeof(chr) * 2);
	if (pcc->cv.chrs == NULL || pcc->cv.ranges == NULL)
		goto out_of_memory;
	pcc->cv.cclasscode = cclasscode;

	/* As PostgreSQL's builtin/ICU strategies: up to MAX_SIMPLE_CHR, the rest at run time. */
	max_chr = (pg_wchar) MAX_SIMPLE_CHR;

	nmatches = 0;
	for (cur_chr = 0; cur_chr <= max_chr; cur_chr++)
	{
		if ((*probefunc) (cur_chr))
			nmatches++;
		else if (nmatches > 0)
		{
			if (!store_match(pcc, cur_chr - nmatches, nmatches))
				goto out_of_memory;
			nmatches = 0;
		}
	}

	if (nmatches > 0)
		if (!store_match(pcc, cur_chr - nmatches, nmatches))
			goto out_of_memory;

	if (pcc->cv.nchrs == 0)
	{
		free(pcc->cv.chrs);
		pcc->cv.chrs = NULL;
		pcc->cv.chrspace = 0;
	}
	else if (pcc->cv.nchrs < pcc->cv.chrspace)
	{
		newchrs = (chr *) realloc(pcc->cv.chrs,
								  pcc->cv.nchrs * sizeof(chr));
		if (newchrs == NULL)
			goto out_of_memory;
		pcc->cv.chrs = newchrs;
		pcc->cv.chrspace = pcc->cv.nchrs;
	}
	if (pcc->cv.nranges == 0)
	{
		free(pcc->cv.ranges);
		pcc->cv.ranges = NULL;
		pcc->cv.rangespace = 0;
	}
	else if (pcc->cv.nranges < pcc->cv.rangespace)
	{
		newchrs = (chr *) realloc(pcc->cv.ranges,
								  pcc->cv.nranges * sizeof(chr) * 2);
		if (newchrs == NULL)
			goto out_of_memory;
		pcc->cv.ranges = newchrs;
		pcc->cv.rangespace = pcc->cv.nranges;
	}

	pcc->next = pg_ctype_cache_list;
	pg_ctype_cache_list = pcc;

	return &pcc->cv;

out_of_memory:
	free(pcc->cv.chrs);
	free(pcc->cv.ranges);
	free(pcc);

	return NULL;
}
