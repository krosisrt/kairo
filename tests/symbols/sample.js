// greet in a comment
const LIMIT = 10;

class Greeter {
  #secret = 1;
  constructor(name) { this.name = name; }
  greet() { return "greet " + this.name; }
}

function greetAll(people) {
  return people.map((p) => new Greeter(p).greet());
}

const shout = (s) => s.toUpperCase();

module.exports = { greetAll, helper: function () { return shout("x"); } };
