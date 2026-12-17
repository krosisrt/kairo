"""Module docstring mentioning greet."""
from dataclasses import dataclass

MAX_RETRIES = 3
default_name = "world"


@dataclass
class Point:
    x: int
    y: int

    def norm(self):
        return (self.x ** 2 + self.y ** 2) ** 0.5


class Greeter:
    def __init__(self, name):
        self.name = name

    def greet(self):
        # greet in a comment doesn't count
        return f"hello {self.name}, greet"

    @staticmethod
    def helper():
        def inner():
            return greet_all([])
        return inner


def greet_all(people):
    return [Greeter(p).greet() for p in people]
