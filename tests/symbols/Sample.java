package demo;

// greet in a comment
public class Greeter implements Named {
    public static final int MAX = 3;
    private String name;

    public Greeter(String name) { this.name = name; }

    public String greet() { return "greet " + name; }

    enum Mood { HAPPY, SAD }

    record Pair(int a, int b) {}
}

interface Named {
    String greet();
}
