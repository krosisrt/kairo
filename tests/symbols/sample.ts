// greet in a comment
export interface Named {
  name: string;
  greet(): string;
}

export type Id = string | number;

export enum Color { Red, Green }

const LIMIT = 10;

export class Greeter implements Named {
  name: string;
  private count = 0;

  constructor(name: string) {
    this.name = name;
  }

  greet(): string {
    this.count++;
    return `hello ${this.name}`;
  }
}

export function greetAll(people: Named[]): string[] {
  return people.map((p) => p.greet());
}

export const shout = (s: string) => s.toUpperCase();

namespace Util {
  export function pad(s: string) { return " " + s; }
}
