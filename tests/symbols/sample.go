package main

// greet in a comment
import "fmt"

const Limit = 3

var defaultName = "world"

type Greeter struct {
	Name string
}

type Namer interface {
	Greet() string
}

type ID = string

func (g *Greeter) Greet() string {
	return "hello " + g.Name
}

func greetAll(people []Greeter) {
	for _, p := range people {
		fmt.Println(p.Greet())
	}
}
