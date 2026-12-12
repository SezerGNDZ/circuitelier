// Circuitelier: matrix keypad reader. Same API as the Keypad library;
// on a real board the same code also compiles with the original Keypad library.
//
// Scanning: rows are INPUT_PULLUP; each column is driven LOW in turn, and the key on a row that reads LOW is pressed.
#pragma once
#include <Arduino.h>
#include "Key.h"

#define makeKeymap(x) ((char *)x)
#define LIST_MAX 10 // max keys tracked at once
#define MAPSIZE 10  // max rows

typedef struct {
  byte rows;
  byte columns;
} KeypadSize;

class Keypad : public Key {
public:
  Keypad(char *userKeymap, byte *row, byte *col, byte numRows, byte numCols);

  virtual void pin_mode(byte pinNum, byte mode) { pinMode(pinNum, mode); }
  virtual void pin_write(byte pinNum, boolean level) { digitalWrite(pinNum, level); }
  virtual int pin_read(byte pinNum) { return digitalRead(pinNum); }

  uint bitMap[MAPSIZE];
  Key key[LIST_MAX];
  unsigned long holdTimer;

  char getKey();
  bool getKeys();
  KeyState getState();
  void begin(char *userKeymap);
  bool isPressed(char keyChar);
  void setDebounceTime(uint);
  void setHoldTime(uint);
  void addEventListener(void (*listener)(char));
  int findInList(char keyChar);
  int findInList(int keyCode);
  char waitForKey();
  bool keyStateChanged();
  byte numKeys();

private:
  unsigned long startTime;
  char *keymap;
  byte *rowPins;
  byte *columnPins;
  KeypadSize sizeKpd;
  uint debounceTime;
  uint holdTime;
  bool single_key;
  void (*keypadEventListener)(char);

  void scanKeys();
  bool updateList();
  void nextKeyState(byte n, boolean button);
  void transitionTo(byte n, KeyState nextState);
};
