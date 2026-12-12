// Circuitelier graphics library: lines, shapes and 5x7 text.
#include "Adafruit_GFX.h"
#include "da_font5x7.h"

#define SWAP16(a, b) { int16_t t = a; a = b; b = t; }

Adafruit_GFX::Adafruit_GFX(int16_t w, int16_t h) : WIDTH(w), HEIGHT(h), _width(w), _height(h) {}

void Adafruit_GFX::setRotation(uint8_t r) {
  rotation = r & 3;
  if (rotation & 1) { _width = HEIGHT; _height = WIDTH; }
  else { _width = WIDTH; _height = HEIGHT; }
}

void Adafruit_GFX::drawFastHLine(int16_t x, int16_t y, int16_t w, uint16_t color) {
  for (int16_t i = 0; i < w; i++) drawPixel(x + i, y, color);
}

void Adafruit_GFX::drawFastVLine(int16_t x, int16_t y, int16_t h, uint16_t color) {
  for (int16_t i = 0; i < h; i++) drawPixel(x, y + i, color);
}

// Bresenham line
void Adafruit_GFX::drawLine(int16_t x0, int16_t y0, int16_t x1, int16_t y1, uint16_t color) {
  bool steep = abs(y1 - y0) > abs(x1 - x0);
  if (steep) { SWAP16(x0, y0); SWAP16(x1, y1); }
  if (x0 > x1) { SWAP16(x0, x1); SWAP16(y0, y1); }
  int16_t dx = x1 - x0, dy = abs(y1 - y0), err = dx / 2, ystep = y0 < y1 ? 1 : -1;
  for (; x0 <= x1; x0++) {
    if (steep) drawPixel(y0, x0, color); else drawPixel(x0, y0, color);
    err -= dy;
    if (err < 0) { y0 += ystep; err += dx; }
  }
}

void Adafruit_GFX::drawRect(int16_t x, int16_t y, int16_t w, int16_t h, uint16_t color) {
  drawFastHLine(x, y, w, color);
  drawFastHLine(x, y + h - 1, w, color);
  drawFastVLine(x, y, h, color);
  drawFastVLine(x + w - 1, y, h, color);
}

void Adafruit_GFX::fillRect(int16_t x, int16_t y, int16_t w, int16_t h, uint16_t color) {
  for (int16_t i = 0; i < h; i++) drawFastHLine(x, y + i, w, color);
}

void Adafruit_GFX::fillScreen(uint16_t color) { fillRect(0, 0, _width, _height, color); }

// midpoint circle algorithm; corners: 1 top left, 2 top right, 4 bottom right, 8 bottom left
void Adafruit_GFX::circleHelper(int16_t x0, int16_t y0, int16_t r, uint8_t corners, int16_t delta, uint16_t color, bool fill) {
  int16_t f = 1 - r, ddx = 1, ddy = -2 * r, x = 0, y = r;
  while (x < y) {
    if (f >= 0) { y--; ddy += 2; f += ddy; }
    x++; ddx += 2; f += ddx;
    if (fill) {
      if (corners & 1) { drawFastVLine(x0 + x, y0 - y, 2 * y + 1 + delta, color); drawFastVLine(x0 + y, y0 - x, 2 * x + 1 + delta, color); }
      if (corners & 2) { drawFastVLine(x0 - x, y0 - y, 2 * y + 1 + delta, color); drawFastVLine(x0 - y, y0 - x, 2 * x + 1 + delta, color); }
    } else {
      if (corners & 4) { drawPixel(x0 + x, y0 + y, color); drawPixel(x0 + y, y0 + x, color); }
      if (corners & 2) { drawPixel(x0 + x, y0 - y, color); drawPixel(x0 + y, y0 - x, color); }
      if (corners & 8) { drawPixel(x0 - y, y0 + x, color); drawPixel(x0 - x, y0 + y, color); }
      if (corners & 1) { drawPixel(x0 - y, y0 - x, color); drawPixel(x0 - x, y0 - y, color); }
    }
  }
}

void Adafruit_GFX::drawCircle(int16_t x0, int16_t y0, int16_t r, uint16_t color) {
  drawPixel(x0, y0 + r, color); drawPixel(x0, y0 - r, color);
  drawPixel(x0 + r, y0, color); drawPixel(x0 - r, y0, color);
  circleHelper(x0, y0, r, 15, 0, color, false);
}

void Adafruit_GFX::fillCircle(int16_t x0, int16_t y0, int16_t r, uint16_t color) {
  drawFastVLine(x0, y0 - r, 2 * r + 1, color);
  circleHelper(x0, y0, r, 3, 0, color, true);
}

void Adafruit_GFX::drawRoundRect(int16_t x, int16_t y, int16_t w, int16_t h, int16_t r, uint16_t color) {
  drawFastHLine(x + r, y, w - 2 * r, color);
  drawFastHLine(x + r, y + h - 1, w - 2 * r, color);
  drawFastVLine(x, y + r, h - 2 * r, color);
  drawFastVLine(x + w - 1, y + r, h - 2 * r, color);
  circleHelper(x + r, y + r, r, 1, 0, color, false);
  circleHelper(x + w - r - 1, y + r, r, 2, 0, color, false);
  circleHelper(x + w - r - 1, y + h - r - 1, r, 4, 0, color, false);
  circleHelper(x + r, y + h - r - 1, r, 8, 0, color, false);
}

void Adafruit_GFX::fillRoundRect(int16_t x, int16_t y, int16_t w, int16_t h, int16_t r, uint16_t color) {
  fillRect(x + r, y, w - 2 * r, h, color);
  circleHelper(x + w - r - 1, y + r, r, 1, h - 2 * r - 1, color, true);
  circleHelper(x + r, y + r, r, 2, h - 2 * r - 1, color, true);
}

void Adafruit_GFX::drawTriangle(int16_t x0, int16_t y0, int16_t x1, int16_t y1, int16_t x2, int16_t y2, uint16_t color) {
  drawLine(x0, y0, x1, y1, color);
  drawLine(x1, y1, x2, y2, color);
  drawLine(x2, y2, x0, y0, color);
}

// filled triangle by scanlines
void Adafruit_GFX::fillTriangle(int16_t x0, int16_t y0, int16_t x1, int16_t y1, int16_t x2, int16_t y2, uint16_t color) {
  if (y0 > y1) { SWAP16(y0, y1); SWAP16(x0, x1); }
  if (y1 > y2) { SWAP16(y2, y1); SWAP16(x2, x1); }
  if (y0 > y1) { SWAP16(y0, y1); SWAP16(x0, x1); }
  for (int16_t y = y0; y <= y2; y++) {
    long a, b;
    a = (y2 == y0) ? x0 : x0 + (long)(x2 - x0) * (y - y0) / (y2 - y0);
    if (y < y1) b = (y1 == y0) ? x0 : x0 + (long)(x1 - x0) * (y - y0) / (y1 - y0);
    else b = (y2 == y1) ? x1 : x1 + (long)(x2 - x1) * (y - y1) / (y2 - y1);
    if (a > b) { long t = a; a = b; b = t; }
    drawFastHLine(a, y, b - a + 1, color);
  }
}

// PROGMEM bitmap: row by row, each byte is 8 pixels (bit7 = left)
void Adafruit_GFX::drawBitmap(int16_t x, int16_t y, const uint8_t *bitmap, int16_t w, int16_t h, uint16_t color) {
  int16_t bw = (w + 7) / 8;
  for (int16_t j = 0; j < h; j++)
    for (int16_t i = 0; i < w; i++)
      if (pgm_read_byte(&bitmap[j * bw + i / 8]) & (0x80 >> (i & 7))) drawPixel(x + i, y + j, color);
}

void Adafruit_GFX::drawBitmap(int16_t x, int16_t y, const uint8_t *bitmap, int16_t w, int16_t h, uint16_t color, uint16_t bg) {
  int16_t bw = (w + 7) / 8;
  for (int16_t j = 0; j < h; j++)
    for (int16_t i = 0; i < w; i++)
      drawPixel(x + i, y + j, (pgm_read_byte(&bitmap[j * bw + i / 8]) & (0x80 >> (i & 7))) ? color : bg);
}

void Adafruit_GFX::drawChar(int16_t x, int16_t y, unsigned char c, uint16_t color, uint16_t bg, uint8_t size) {
  if (c < 32 || c > 126) c = '?';
  for (int8_t i = 0; i < 6; i++) {
    uint8_t line = i < 5 ? pgm_read_byte(&da_font5x7[(c - 32) * 5 + i]) : 0;
    for (int8_t j = 0; j < 8; j++, line >>= 1) {
      bool on = line & 1;
      if (!on && bg == color) continue;
      uint16_t col = on ? color : bg;
      if (size == 1) drawPixel(x + i, y + j, col);
      else fillRect(x + i * size, y + j * size, size, size, col);
    }
  }
}

size_t Adafruit_GFX::write(uint8_t c) {
  if (c == '\n') { cursor_x = 0; cursor_y += textsize * 8; }
  else if (c != '\r') {
    if (wrap && cursor_x + textsize * 6 > _width) { cursor_x = 0; cursor_y += textsize * 8; }
    drawChar(cursor_x, cursor_y, c, textcolor, textbgcolor, textsize);
    cursor_x += textsize * 6;
  }
  return 1;
}
