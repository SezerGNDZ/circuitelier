// Circuitelier: servo driver. Same API as the Arduino Servo library.
// Uses Timer1 (so analogWrite doesn't work on pins 9 and 10, as with the real library).
#pragma once
#include <Arduino.h>

#define MIN_PULSE_WIDTH 544
#define MAX_PULSE_WIDTH 2400
#define DEFAULT_PULSE_WIDTH 1500
#define MAX_SERVOS 12
#define INVALID_SERVO 255

class Servo {
public:
  Servo();
  uint8_t attach(int pin);
  uint8_t attach(int pin, int min, int max);
  void detach();
  void write(int value);            // 0-180 degrees (544 and above count as microseconds)
  void writeMicroseconds(int value);
  int read();
  int readMicroseconds();
  bool attached();

private:
  uint8_t index;
  int min_us, max_us;
};
