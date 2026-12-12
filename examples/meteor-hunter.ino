// METEOR HUNTER - Circuitelier example game
//
// Controls (keypad or computer keyboard):
//   2 = up, 8 = down, 5 = fire (hold: rapid fire), * = start / pause
//   Holding D on the title screen (2 s) clears the high score.
//
// The high score is stored in the EEPROM: it survives a power-off and uploading new code.
//
// OLED (I2C 0x3C): playfield      LCD 16x2 (I2C 0x27): score, lives, level, high score
// Keypad: rows D9-D6, columns D5-D2      Buzzer: D10 (sound effects)
#include <Wire.h>
#include <EEPROM.h>
#include <Keypad.h>
#include <LiquidCrystal_I2C.h>
#include <Adafruit_GFX.h>
#include <Adafruit_SSD1306.h>

const byte BUZZER = 10;
char keys[4][4] = {{'1','2','3','A'}, {'4','5','6','B'}, {'7','8','9','C'}, {'*','0','#','D'}};
byte rowPins[4] = {9, 8, 7, 6};
byte colPins[4] = {5, 4, 3, 2};
Keypad keypad = Keypad(makeKeymap(keys), rowPins, colPins, 4, 4);
LiquidCrystal_I2C lcd(0x27, 16, 2);
Adafruit_SSD1306 oled(128, 64, &Wire, -1);

// bitmaps (one byte per row, the leftmost bit is the leftmost pixel)
const uint8_t SHIP[] PROGMEM = {0xC0, 0x70, 0x7C, 0xFF, 0x7C, 0x70, 0xC0};
const uint8_t HEART[] PROGMEM = {0x6C, 0xFE, 0xFE, 0x7C, 0x38, 0x10};
byte lcdHeart[8] = {0, 10, 31, 31, 31, 14, 4, 0};
byte lcdShip[8] = {0, 24, 14, 31, 14, 24, 0, 0};

struct Meteor { int x, y; byte r, speed; bool active; };
struct Bullet { int x, y; bool active; };
Meteor met[6];
Bullet bul[5];
byte starX[14], starY[14];
int shipY = 38, score = 0, highScore = 0;
unsigned long clearStart = 0;
bool cleared = false;
byte lives = 3, level = 1, shield = 0, explosion = 0;
int explosionX, explosionY;
enum State { TITLE, PLAYING, PAUSED, OVER };
State state = TITLE;
unsigned long lastShot = 0, lastFrame = 0;
bool lcdChanged = true;

// ---------- sound: note sequences played in the background (frequency Hz, duration ms), end with 0,0 ----------
const uint16_t S_FIRE[]    PROGMEM = {1800, 14, 1300, 14, 0, 0};
const uint16_t S_EXPLODE[] PROGMEM = {420, 25, 260, 25, 160, 45, 0, 0};
const uint16_t S_HIT[]     PROGMEM = {700, 70, 520, 70, 340, 70, 160, 220, 0, 0};
const uint16_t S_LEVEL[]   PROGMEM = {523, 70, 659, 70, 784, 70, 1047, 200, 0, 0};
const uint16_t S_START[]   PROGMEM = {659, 90, 784, 90, 988, 90, 1319, 220, 0, 0};
const uint16_t S_OVER[]    PROGMEM = {784, 240, 659, 240, 523, 240, 392, 600, 0, 0};
const uint16_t *playing = 0;
byte noteNo = 0;
unsigned long noteEnd = 0;

void playSound(const uint16_t *seq) { playing = seq; noteNo = 0; noteEnd = 0; }

void updateSound() {
  if (!playing || millis() < noteEnd) return;
  uint16_t f = pgm_read_word(&playing[noteNo * 2]);
  uint16_t ms = pgm_read_word(&playing[noteNo * 2 + 1]);
  if (ms == 0) { noTone(BUZZER); playing = 0; return; }
  tone(BUZZER, f);
  noteEnd = millis() + ms;
  noteNo++;
}

// ---------- LCD ----------
void printNumber(int n, byte digits) {
  char b[6];
  for (int i = digits - 1; i >= 0; i--) { b[i] = '0' + n % 10; n /= 10; }
  b[digits] = 0;
  lcd.print(b);
}

void updateLcd() {
  lcd.setCursor(0, 0);
  if (state == TITLE) {
    lcd.write(byte(1)); lcd.print(" METEOR HUNTER ");
    lcd.setCursor(0, 1); lcd.print("HI "); printNumber(highScore, 5); lcd.print(" *:START");
    return;
  }
  if (state == OVER) {
    lcd.print("   GAME OVER!   ");
    lcd.setCursor(0, 1); lcd.print("SCORE "); printNumber(score, 5); lcd.print(score >= highScore && score > 0 ? "  HI!" : " *:GO");
    return;
  }
  lcd.print("SCORE "); printNumber(score, 5); lcd.print(state == PAUSED ? " STOP" : "  LV"); if (state != PAUSED) lcd.print(level);
  lcd.setCursor(0, 1);
  for (byte i = 0; i < 3; i++) lcd.write(i < lives ? byte(0) : byte(' '));
  lcd.print("    HI "); printNumber(highScore, 5); lcd.print(" ");
}

// ---------- game ----------
void newGame() {
  score = 0; lives = 3; level = 1; shipY = 38; shield = 30; explosion = 0;
  for (byte i = 0; i < 6; i++) met[i].active = false;
  for (byte i = 0; i < 5; i++) bul[i].active = false;
  state = PLAYING;
  lcd.clear();
  lcdChanged = true;
  playSound(S_START);
}

void spawnMeteor() {
  for (byte i = 0; i < 6; i++) {
    if (met[i].active) continue;
    met[i].r = random(3, 8);
    met[i].x = 128 + met[i].r;
    met[i].y = random(19 + met[i].r, 64 - met[i].r);
    met[i].speed = random(1, 3) + level / 2;
    met[i].active = true;
    return;
  }
}

void gameStep(bool up, bool down, bool fire) {
  if (up && shipY > 20) shipY -= 3;
  if (down && shipY < 60) shipY += 3;
  if (fire && millis() - lastShot > 170) {
    for (byte i = 0; i < 5; i++) {
      if (!bul[i].active) {
        bul[i].x = 13; bul[i].y = shipY; bul[i].active = true;
        lastShot = millis();
        if (!playing) playSound(S_FIRE);
        break;
      }
    }
  }
  for (byte i = 0; i < 5; i++) {
    if (!bul[i].active) continue;
    bul[i].x += 6;
    if (bul[i].x > 127) bul[i].active = false;
  }
  if (random(100) < 5 + level * 2) spawnMeteor();
  for (byte i = 0; i < 6; i++) {
    Meteor &m = met[i];
    if (!m.active) continue;
    m.x -= m.speed;
    if (m.x < -m.r) { m.active = false; continue; }
    // hit by a bullet?
    for (byte j = 0; j < 5; j++) {
      if (bul[j].active && abs(bul[j].x + 2 - m.x) <= m.r + 2 && abs(bul[j].y - m.y) <= m.r) {
        bul[j].active = false; m.active = false;
        score += (9 - m.r) * 5;
        explosion = 6; explosionX = m.x; explosionY = m.y;
        playSound(S_EXPLODE);
        if (score > highScore) highScore = score;   // written to the EEPROM when the game ends (not on every hit)
        if (score >= level * 150) { level++; playSound(S_LEVEL); }
        lcdChanged = true;
        break;
      }
    }
    // hit the ship?
    if (m.active && shield == 0 && abs(m.x - 8) < m.r + 4 && abs(m.y - shipY) < m.r + 3) {
      m.active = false;
      lives--;
      shield = 45;
      explosion = 6; explosionX = 8; explosionY = shipY;
      lcdChanged = true;
      if (lives == 0) { state = OVER; playSound(S_OVER); saveHighScore(); }
      else playSound(S_HIT);
    }
  }
  if (shield) shield--;
}

void stars() {
  for (byte i = 0; i < 14; i++) {
    oled.drawPixel(starX[i], starY[i], SSD1306_WHITE);
    if (state == PLAYING || state == TITLE) {
      if (starX[i] < 1 + (i & 1)) { starX[i] = 127; starY[i] = random(18, 64); }
      else starX[i] -= 1 + (i & 1);
    }
  }
}

void draw() {
  oled.clearDisplay();
  oled.setTextColor(SSD1306_WHITE);
  oled.setTextSize(1);
  if (state == TITLE) {
    stars();
    oled.setTextSize(2);
    oled.setCursor(28, 0); oled.print("METEOR");
    oled.setCursor(28, 20); oled.print("HUNTER");
    oled.setTextSize(1);
    oled.setCursor(16, 42); oled.print("2/8 move  5 fire");
    oled.setCursor(34, 54); oled.print("* to start");
    oled.fillCircle(10, 26, 6, SSD1306_WHITE);
    oled.fillCircle(116, 30, 4, SSD1306_WHITE);
    oled.display();
    return;
  }
  // top strip: score and lives
  oled.setCursor(0, 4); oled.print("SCORE "); oled.print(score);
  for (byte i = 0; i < lives; i++) oled.drawBitmap(100 + i * 9, 4, HEART, 7, 6, SSD1306_WHITE);
  oled.drawFastHLine(0, 15, 128, SSD1306_WHITE);
  stars();
  if (shield == 0 || (shield / 3) % 2) oled.drawBitmap(4, shipY - 3, SHIP, 8, 7, SSD1306_WHITE);
  for (byte i = 0; i < 5; i++)
    if (bul[i].active) oled.drawFastHLine(bul[i].x, bul[i].y, 4, SSD1306_WHITE);
  for (byte i = 0; i < 6; i++) {
    if (!met[i].active) continue;
    oled.fillCircle(met[i].x, met[i].y, met[i].r, SSD1306_WHITE);
    oled.drawPixel(met[i].x - 1, met[i].y - 1, SSD1306_BLACK);
    if (met[i].r > 4) oled.fillCircle(met[i].x + 2, met[i].y + 1, 1, SSD1306_BLACK);
  }
  if (explosion) {
    oled.drawCircle(explosionX, explosionY, 9 - explosion, SSD1306_WHITE);
    oled.drawCircle(explosionX, explosionY, (9 - explosion) / 2, SSD1306_WHITE);
    explosion--;
  }
  if (state == PAUSED) {
    oled.fillRect(30, 30, 68, 16, SSD1306_BLACK);
    oled.drawRect(30, 30, 68, 16, SSD1306_WHITE);
    oled.setCursor(46, 34); oled.print("PAUSED");
  }
  if (state == OVER) {
    oled.fillRect(8, 24, 112, 30, SSD1306_BLACK);
    oled.drawRect(8, 24, 112, 30, SSD1306_WHITE);
    oled.setTextSize(2); oled.setCursor(11, 28); oled.print("GAME OVER");
    oled.setTextSize(1); oled.setCursor(34, 44); oled.print("* new game");
  }
  oled.display();
}

// EEPROM layout: signature at address 0, high score at 2. On a new chip every byte is 0xFF,
// so if the signature does not match, the high score is taken as 0.
const uint16_t SIGNATURE = 0xDA4E;
struct Record { uint16_t signature; int highScore; };

void loadHighScore() {
  Record k;
  EEPROM.get(0, k);
  highScore = (k.signature == SIGNATURE && k.highScore >= 0) ? k.highScore : 0;
}

void saveHighScore() {
  Record k = { SIGNATURE, highScore };
  EEPROM.put(0, k);   // put only writes the bytes that changed: it does not wear out the EEPROM
}

void setup() {
  loadHighScore();
  lcd.init();
  lcd.backlight();
  lcd.createChar(0, lcdHeart);
  lcd.createChar(1, lcdShip);
  oled.begin(SSD1306_SWITCHCAPVCC, 0x3C);
  Wire.setClock(400000); // fast I2C: one screen frame takes ~25 ms
  for (byte i = 0; i < 14; i++) { starX[i] = random(128); starY[i] = random(18, 64); }
  updateLcd();
}

void loop() {
  updateSound();
  if (millis() - lastFrame < 30) return;
  lastFrame = millis();

  // keys: the ones held down and the newly pressed ones
  keypad.getKeys();
  bool up = false, down = false, fire = false, star = false, dHeld = false;
  for (byte i = 0; i < LIST_MAX; i++) {
    KeyState s = keypad.key[i].kstate;
    char k = keypad.key[i].kchar;
    if (s == PRESSED || s == HOLD) {
      if (k == '2') up = true;
      if (k == '8') down = true;
      if (k == '5') fire = true;
    }
    if (k == '*' && s == PRESSED && keypad.key[i].stateChanged) star = true;
    if (k == 'D' && s == HOLD) dHeld = true;
  }
  // holding D for 2 seconds on the title screen clears the high score (the HOLD state starts after 0.5 s)
  if (state != TITLE || !dHeld) { clearStart = 0; cleared = false; }
  else if (clearStart == 0) clearStart = millis();
  if (clearStart && !cleared && millis() - clearStart >= 1500) {
    cleared = true; highScore = 0; saveHighScore(); playSound(S_HIT); lcdChanged = true; }

  if (star) {
    if (state == TITLE || state == OVER) { randomSeed(micros()); newGame(); }
    else if (state == PLAYING) { state = PAUSED; noTone(BUZZER); playing = 0; }
    else if (state == PAUSED) state = PLAYING;
    lcdChanged = true;
  }
  if (state == PLAYING) gameStep(up, down, fire);
  draw();
  if (lcdChanged) { updateLcd(); lcdChanged = false; }
}
