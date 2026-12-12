// Circuitelier: SSD1306 128x64 / 128x32 I2C OLED driver.
// Same API as Adafruit_SSD1306; on a real board the same code also compiles with the original library.
#pragma once
#include <Arduino.h>
#include <Wire.h>
#include <Adafruit_GFX.h>

#define SSD1306_BLACK 0
#define SSD1306_WHITE 1
#define SSD1306_INVERSE 2
#define BLACK SSD1306_BLACK
#define WHITE SSD1306_WHITE
#define INVERSE SSD1306_INVERSE
#define SSD1306_SWITCHCAPVCC 0x02
#define SSD1306_EXTERNALVCC 0x01

class Adafruit_SSD1306 : public Adafruit_GFX {
public:
  Adafruit_SSD1306(uint8_t w, uint8_t h, TwoWire *twi = &Wire, int8_t rst_pin = -1, uint32_t clkDuring = 400000UL, uint32_t clkAfter = 100000UL);
  ~Adafruit_SSD1306();
  bool begin(uint8_t switchvcc = SSD1306_SWITCHCAPVCC, uint8_t i2caddr = 0x3C, bool reset = true, bool periphBegin = true);
  void display();
  void clearDisplay();
  void invertDisplay(bool i);
  void dim(bool dim);
  void drawPixel(int16_t x, int16_t y, uint16_t color) override;
  bool getPixel(int16_t x, int16_t y);
  uint8_t *getBuffer() { return buffer; }
  void ssd1306_command(uint8_t c);
  void startscrollright(uint8_t start, uint8_t stop);
  void startscrollleft(uint8_t start, uint8_t stop);
  void stopscroll();

private:
  TwoWire *wire;
  uint8_t *buffer = nullptr;
  uint8_t addr = 0x3C;
  void commands(const uint8_t *c, uint8_t n);
};
