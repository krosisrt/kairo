import { describe, expect, it, vi } from 'vitest';
import { NameBook, namesFor, type Name, type Names } from './names';
import { namePlace } from './sqlNames';

const name = (n: string, kind: Name['kind'] = 'table'): Name => ({ name: n, sql: /^[a-z_]+$/.test(n) ? n : `"${n}"`, kind, detail: '' });
const some = (more: boolean, ...n: string[]): Names => ({ items: n.map((x) => name(x)), more });

/** A database with a few tables, that counts what it is asked. */
function database(limit = 100) {
  const tables: Record<string, string[]> = { '': ['orders', 'order_items', 'customers'], sales: ['orders', 'Order Lines'] };
  const columns: Record<string, string[]> = { orders: ['id', 'status'], customers: ['id', 'name'], 'sales."Order Lines"': ['total'] };
  return {
    names: vi.fn(async (schema: string | null, prefix: string): Promise<Names | null> => {
      const all = (tables[schema ?? ''] ?? []).filter((t) => t.toLowerCase().startsWith(prefix));
      return some(all.length > limit, ...all.slice(0, limit));
    }),
    columns: vi.fn(async (table: string): Promise<Names | null> => ({ items: (columns[table] ?? []).map((c) => name(c, 'column')), more: false })),
  };
}
async function offered(marked: string, db = database(), dialect = 'postgres') {
  const pos = marked.indexOf('|');
  const place = namePlace(marked.replace('|', ''), pos, dialect);
  return place && (await namesFor(place, new NameBook(db))).items.map((i) => i.sql);
}

describe('the names offered', () => {
  it('are tables where a table goes, and what the query makes itself', async () => {
    expect(await offered('select * from ord|')).toEqual(['orders', 'order_items']);
    expect(await offered('select * from sales.ord|')).toEqual(['orders', '"Order Lines"']);
    expect(await offered('with x as (select 1) select * from |')).toEqual(['x', 'orders', 'order_items', 'customers']);
  });
  it('are columns of the statement’s tables elsewhere, each once', async () => {
    expect(await offered('select | from orders o join customers on true')).toEqual(['o', 'customers', 'id', 'status', 'name']);
    expect(await offered('select |')).toEqual([]);
  });
  it('are one table’s columns after its name or its alias', async () => {
    expect(await offered('select O.| from orders o')).toEqual(['id', 'status']);
    expect(await offered('select orders.| from orders')).toEqual(['id', 'status']);
    expect(await offered('select [ORDERS].| from orders', database(), 'sqlite')).toEqual([]);
    expect(await offered('select `orders`.| from orders', database(), 'sqlite')).toEqual(['id', 'status']);
    expect(await offered('select l.| from sales."Order Lines" l')).toEqual(['total']);
    expect(await offered('select sales."Order Lines".| from x')).toEqual(['total']);
    expect(await offered('with x as (select 1) select x.| from x')).toEqual([]);
  });
});

describe('the book of names', () => {
  it('asks again only when there were more', async () => {
    const all = database();
    const book = new NameBook(all);
    await book.tables(null, 'o');
    expect((await book.tables(null, 'ORDER_')).items.map((i) => i.name)).toEqual(['order_items']);
    expect(all.names).toHaveBeenCalledTimes(1);
    const few = database(1);
    const cut = new NameBook(few);
    await cut.tables(null, 'o');
    expect((await cut.tables(null, 'order_')).items.map((i) => i.name)).toEqual(['order_items']);
    expect(few.names).toHaveBeenCalledTimes(2);
  });
  it('keeps no failure, no busy answer and no nothing', async () => {
    const answers = [Promise.reject(new Error('gone')), Promise.resolve(null), Promise.resolve(some(false)), Promise.resolve(some(false, 'id'))];
    const db = { ...database(), columns: vi.fn(() => answers.shift() as Promise<Names | null>) };
    const book = new NameBook(db);
    for (let i = 0; i < 3; i++) expect((await book.columns('t')).items).toEqual([]);
    expect((await book.columns('t')).items).toHaveLength(1);
    await book.columns('t');
    expect(db.columns).toHaveBeenCalledTimes(4);
    book.clear();
    db.columns.mockResolvedValue(some(false));
    expect((await book.columns('t')).items).toEqual([]);
  });
});
