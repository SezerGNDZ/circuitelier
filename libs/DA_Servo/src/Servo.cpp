// Each servo gets its pulse in turn: Timer1 counts in 0.5 µs steps, the compare interrupt
// ends one servo's pulse and starts the next; after the last servo the 20 ms frame is filled up.
#include "Servo.h"
#include <avr/interrupt.h>

struct ServoSlot {
  uint8_t pin;
  bool active;
  volatile uint16_t ticks; // pulse width (in 0.5 µs units)
};

static ServoSlot slots[MAX_SERVOS];
static uint8_t count = 0;
static volatile int8_t channel = -1;
static const uint16_t FRAME = 40000; // 20 ms

ISR(TIMER1_COMPA_vect) {
  if (channel < 0) TCNT1 = 0;
  else if (channel < count && slots[channel].active) digitalWrite(slots[channel].pin, LOW);
  channel++;
  if (channel < count) {
    OCR1A = TCNT1 + slots[channel].ticks;
    if (slots[channel].active) digitalWrite(slots[channel].pin, HIGH);
  } else {
    uint16_t t = TCNT1 + 8;
    OCR1A = t < FRAME ? FRAME : t;
    channel = -1;
  }
}

static void startTimer() {
  TCCR1A = 0;
  TCCR1B = _BV(CS11); // /8 -> 0.5 µs
  TCNT1 = 0;
  OCR1A = 100;
  TIFR1 |= _BV(OCF1A);
  TIMSK1 |= _BV(OCIE1A);
}

Servo::Servo() : min_us(MIN_PULSE_WIDTH), max_us(MAX_PULSE_WIDTH) {
  if (count < MAX_SERVOS) {
    index = count++;
    slots[index].ticks = DEFAULT_PULSE_WIDTH * 2;
    slots[index].active = false;
  } else {
    index = INVALID_SERVO;
  }
}

uint8_t Servo::attach(int pin) { return attach(pin, MIN_PULSE_WIDTH, MAX_PULSE_WIDTH); }

uint8_t Servo::attach(int pin, int mn, int mx) {
  if (index == INVALID_SERVO) return INVALID_SERVO;
  min_us = mn;
  max_us = mx;
  pinMode(pin, OUTPUT);
  slots[index].pin = pin;
  bool first = true;
  for (uint8_t i = 0; i < count; i++)
    if (slots[i].active) first = false;
  slots[index].active = true;
  if (first) startTimer();
  return index;
}

void Servo::detach() {
  if (index == INVALID_SERVO) return;
  slots[index].active = false;
  bool any = false;
  for (uint8_t i = 0; i < count; i++)
    if (slots[i].active) any = true;
  if (!any) TIMSK1 &= ~_BV(OCIE1A);
}

void Servo::write(int value) {
  if (value < MIN_PULSE_WIDTH) {
    value = constrain(value, 0, 180);
    value = map(value, 0, 180, min_us, max_us);
  }
  writeMicroseconds(value);
}

void Servo::writeMicroseconds(int value) {
  if (index == INVALID_SERVO) return;
  value = constrain(value, min_us, max_us);
  uint8_t s = SREG;
  cli();
  slots[index].ticks = value * 2;
  SREG = s;
}

int Servo::readMicroseconds() { return index == INVALID_SERVO ? 0 : slots[index].ticks / 2; }

int Servo::read() { return map(readMicroseconds() + 1, min_us, max_us, 0, 180); }

bool Servo::attached() { return index != INVALID_SERVO && slots[index].active; }
