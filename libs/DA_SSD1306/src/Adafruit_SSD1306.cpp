// Circuitelier SSD1306 driver: the frame buffer lives in RAM and display() sends it over I2C.
#include "Adafruit_SSD1306.h"
#include <stdlib.h>
#include <string.h>

Adafruit_SSD1306::Adafruit_SSD1306(uint8_t w, uint8_t h, TwoWire *twi, int8_t, uint32_t, uint32_t)
    : Adafruit_GFX(w, h), wire(twi) {}

Adafruit_SSD1306::~Adafruit_SSD1306() { free(buffer); }

// Control byte 0x00: what follows are commands
void Adafruit_SSD1306::commands(const uint8_t *c, uint8_t n) {
  wire->beginTransmission(addr);
  wire->write((uint8_t)0x00);
  for (uint8_t i = 0; i < n; i++) {
    if (i && (i % 30) == 0) {
      wire->endTransmission();
      wire->beginTransmission(addr);
      wire->write((uint8_t)0x00);
    }
    wire->write(c[i]);
  }
  wire->endTransmission();
}

void Adafruit_SSD1306::ssd1306_command(uint8_t c) { commands(&c, 1); }

bool Adafruit_SSD1306::begin(uint8_t vcc, uint8_t i2caddr, bool, bool periphBegin) {
  if (!buffer) {
    buffer = (uint8_t *)malloc(WIDTH * ((HEIGHT + 7) / 8));
    if (!buffer) return false;
  }
  clearDisplay();
  addr = i2caddr;
  if (periphBegin) wire->begin();
  // does the device answer?
  wire->beginTransmission(addr);
  if (wire->endTransmission() != 0) return false;
  const uint8_t init[] = {
    0xAE,             // display off
    0xD5, 0x80,       // clock divider
    0xA8, (uint8_t)(HEIGHT - 1), // multiplex ratio (rows)
    0xD3, 0x00,       // no vertical offset
    0x40,             // start line 0
    0x8D, (uint8_t)(vcc == SSD1306_EXTERNALVCC ? 0x10 : 0x14), // charge pump
    0x20, 0x00,       // horizontal addressing
    0xA1,             // flip columns (normal view)
    0xC8,             // scan rows top to bottom
    0xDA, (uint8_t)(HEIGHT == 64 ? 0x12 : 0x02),
    0x81, 0xCF,       // contrast
    0xD9, 0xF1,
    0xDB, 0x40,
    0xA4,             // show RAM contents
    0xA6,             // normal (not inverted)
    0x2E,             // scrolling off
    0xAF              // display on
  };
  commands(init, sizeof(init));
  return true;
}

void Adafruit_SSD1306::clearDisplay() {
  if (buffer) memset(buffer, 0, WIDTH * ((HEIGHT + 7) / 8));
}

void Adafruit_SSD1306::drawPixel(int16_t x, int16_t y, uint16_t color) {
  if (!buffer || x < 0 || y < 0 || x >= width() || y >= height()) return;
  int16_t t;
  switch (rotation) {
    case 1: t = x; x = WIDTH - 1 - y; y = t; break;
    case 2: x = WIDTH - 1 - x; y = HEIGHT - 1 - y; break;
    case 3: t = x; x = y; y = HEIGHT - 1 - t; break;
  }
  uint8_t *b = &buffer[x + (y / 8) * WIDTH];
  uint8_t m = 1 << (y & 7);
  if (color == SSD1306_WHITE) *b |= m;
  else if (color == SSD1306_BLACK) *b &= ~m;
  else *b ^= m;
}

bool Adafruit_SSD1306::getPixel(int16_t x, int16_t y) {
  if (!buffer || x < 0 || y < 0 || x >= WIDTH || y >= HEIGHT) return false;
  return buffer[x + (y / 8) * WIDTH] & (1 << (y & 7));
}

void Adafruit_SSD1306::display() {
  if (!buffer) return;
  const uint8_t win[] = {0x22, 0, (uint8_t)((HEIGHT + 7) / 8 - 1), 0x21, 0, (uint8_t)(WIDTH - 1)};
  commands(win, sizeof(win));
  uint16_t n = WIDTH * ((HEIGHT + 7) / 8);
  // the Wire buffer is 32 bytes: 0x40 + 16-byte data chunks
  for (uint16_t i = 0; i < n; i += 16) {
    wire->beginTransmission(addr);
    wire->write((uint8_t)0x40);
    for (uint8_t k = 0; k < 16 && i + k < n; k++) wire->write(buffer[i + k]);
    wire->endTransmission();
  }
}

void Adafruit_SSD1306::invertDisplay(bool i) { ssd1306_command(i ? 0xA7 : 0xA6); }

void Adafruit_SSD1306::dim(bool d) {
  const uint8_t c[] = {0x81, (uint8_t)(d ? 0 : 0xCF)};
  commands(c, 2);
}

void Adafruit_SSD1306::startscrollright(uint8_t start, uint8_t stop) {
  const uint8_t c[] = {0x26, 0, start, 0, stop, 0, 0xFF, 0x2F};
  commands(c, sizeof(c));
}

void Adafruit_SSD1306::startscrollleft(uint8_t start, uint8_t stop) {
  const uint8_t c[] = {0x27, 0, start, 0, stop, 0, 0xFF, 0x2F};
  commands(c, sizeof(c));
}

void Adafruit_SSD1306::stopscroll() { ssd1306_command(0x2E); }
