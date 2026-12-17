/*
 * Kairo stand-in for PostgreSQL's mb/pg_wchar.h: only the types the regex
 * engine uses. Text reaches the engine already as code points.
 */
#ifndef KAIRO_PG_WCHAR_H
#define KAIRO_PG_WCHAR_H

#include <stdbool.h>

typedef unsigned int pg_wchar;
typedef unsigned int Oid;
typedef struct varlena text;

#define InvalidOid ((Oid) 0)

#endif							/* KAIRO_PG_WCHAR_H */
