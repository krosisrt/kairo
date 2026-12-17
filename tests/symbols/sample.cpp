#include <string>
// greet in a comment
namespace demo {

class Greeter {
public:
    Greeter(std::string name);
    std::string greet() const;
    int count() const { return n; }
private:
    std::string name_;
    int n = 0;
};

Greeter::Greeter(std::string name) : name_(name) {}

std::string Greeter::greet() const {
    return "greet " + name_;
}

struct Point { int x, y; };

}  // namespace demo

int main() {
    demo::Greeter g("x");
    g.greet();
}
