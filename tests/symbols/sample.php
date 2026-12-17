<?php
// greet in a comment
namespace Demo;

const MAX = 3;

interface Named { public function greet(); }

trait Loud { public function shout() { return strtoupper($this->greet()); } }

class Greeter implements Named {
    use Loud;
    private $name;

    public function __construct($name) { $this->name = $name; }

    public function greet() { return "greet " . $this->name; }
}

function greet_all($people) {
    return array_map(fn($p) => $p->greet(), $people);
}
