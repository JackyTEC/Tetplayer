/* Runs the Python that comes with the app. Android only lets an app run
   programs from its own package, so this has to be a program there. */
#include <wchar.h>

int Py_BytesMain(int argc, char **argv);

int main(int argc, char **argv) { return Py_BytesMain(argc, argv); }
