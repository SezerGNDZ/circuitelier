// Circuitelier: a key class with the same API as the Keypad library.
#pragma once
#include <Arduino.h>

#define OPEN LOW
#define CLOSED HIGH

typedef unsigned int uint;
typedef enum { IDLE, PRESSED, HOLD, RELEASED } KeyState;

const char NO_KEY = '\0';

class Key {
public:
  char kchar;
  int kcode;
  KeyState kstate;
  boolean stateChanged;

  Key();
  Key(char userKeyChar);
  void key_update(char userKeyChar, KeyState userState, boolean userStatus);
};
