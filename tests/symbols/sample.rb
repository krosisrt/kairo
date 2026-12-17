# greet in a comment
MAX = 3

module Demo
  class Greeter
    def initialize(name)
      @name = name
    end

    def greet
      "greet #{@name}"
    end

    def self.build
      new("x").greet
    end
  end
end

def greet_all(people)
  people.map(&:greet)
end
