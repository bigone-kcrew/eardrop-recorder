#include "check.h"
int main() {
  CHECK_EQ(1 + 1, 2);
  return g_failures ? 1 : 0;
}
