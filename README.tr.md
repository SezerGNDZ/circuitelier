[English](README.md) · **Türkçe**

# Circuitelier

Masaüstünde bir devre atölyesi: tek bir pil ve LED'den Arduino oyununa ya da kendi işlemcine kadar devre kur, çalıştır, dene; yapay zekâ da seninle birlikte tasarlasın.

Circuitelier (eski adıyla Devre Atölyesi), Windows için Rust ve egui ile yazılmış görsel bir devre sandbox'ıdır. En temelden
(güç kaynağı + transistör) başlayıp kapılar, toplayıcılar, hafıza ve sonunda bir bilgisayara kadar devre kurabilirsin. Gerçek
elektrik akımını, mantık kapılarını ve gerçek derlenmiş kodu çalıştıran bir Arduino Uno'yu; breadboard, ekranlar, tuş takımı,
motorlar ve sesi gerçekten duyulan buzzer'larla birlikte simüle eder. Yerleşik MCP sunucusu sayesinde Claude gibi bir yapay
zekâ aynı devreyi senin ekranında canlı olarak kurar; sen de izlersin, sonra gerçeğini kurarsın.

![Claude, Circuitelier'de MCP üzerinden devre tasarlıyor](docs/images/ai-build.gif)

<sub>Claude MCP üzerinden bir ruh hali lambası kuruyor: parçaları ekliyor, yerleştiriyor, Arduino kodunu yazıp yüklüyor; sonra sen düğmeyi çeviriyorsun.</sub>

<table>
<tr>
<td width="50%"><img src="docs/images/traffic-light.gif" alt="Traffic light built from logic gates"><br><sub>Sayaç ve mantık kapılarıyla gerçek LED'leri yakan bir trafik lambası</sub></td>
<td width="50%"><img src="docs/images/da4-processor.gif" alt="DA-4 processor computing Fibonacci"><br><sub>Kapılardan kurulmuş 4 bitlik DA-4 işlemcisi Fibonacci hesaplıyor</sub></td>
</tr>
<tr>
<td><img src="docs/images/sensors-and-motion.gif" alt="Arduino with servo, motor and sensors"><br><sub>Düğmeyi çevir: Arduino servoyu döndürür, ekranı günceller</sub></td>
<td><img src="docs/images/displays.gif" alt="LCD and OLED displays"><br><sub>Gerçek LCD ve OLED kütüphaneleri canlı voltaj grafiği çiziyor</sub></td>
</tr>
</table>

## İçindekiler

- [Hızlı başlangıç (Windows)](#hızlı-başlangıç-windows)
- [Yapay zekâ bağlamak](#yapay-zekâ-bağlamak)
- [Dosyaların nerede](#dosyaların-nerede)
- [Diller](#diller)
- [Kaynaktan derlemek](#kaynaktan-derlemek)
- [Neler var](#neler-var)
- [Arayüz](#arayüz)
- [Projelerim ve bloklar](#projelerim-ve-bloklar)
- [Kendi işlemcin: DA-4 ve assembly](#kendi-işlemcin-da-4-ve-assembly)
- [Arduino Uno](#arduino-uno)
- [Breadboard](#breadboard)
- [Sensörler ve hareket](#sensörler-ve-hareket)
- [Ekranlar (LCD ve OLED)](#ekranlar-lcd-ve-oled)
- [Tuş takımı ve klavye](#tuş-takımı-ve-klavye)
- [Gerçek ses](#gerçek-ses)
- [Oyun: Meteor Avcısı](#oyun-meteor-avcısı)
- [Kontroller](#kontroller)
- [Arduino projesi tasarlatmak](#arduino-projesi-tasarlatmak)
- [Devre denetimi](#devre-denetimi)
- [Kod yapısı](#kod-yapısı)
- [Katkıda bulunmak](#katkıda-bulunmak)
- [Lisans](#lisans)

## Hızlı başlangıç (Windows)

1. [Releases sayfasından](https://github.com/SezerGNDZ/circuitelier/releases/latest) en son `circuitelier-windows-x64.zip` dosyasını indir.
2. İstediğin bir yere aç (masaüstü, USB bellek...).
3. `circuitelier.exe` dosyasını çalıştır.

Kurulum yoktur, yönetici yetkisi gerekmez.

Exe dijital olarak imzalı olmadığı için Windows SmartScreen ilk açılışta uyarı verebilir. **Ek bilgi → Yine de çalıştır**'a tıkla.

**İsteğe bağlı:** kendi Arduino kodunu derlemek için [Arduino IDE 2](https://www.arduino.cc/en/software) (ya da `arduino:avr`
çekirdeğiyle `arduino-cli`) kur. Simülatör onsuz da çalışır; örnekler derlenmiş olarak gelir.

## Yapay zekâ bağlamak

Circuitelier'in içinde bir [MCP](https://modelcontextprotocol.io) sunucusu var. Ona bağlanan bir yapay zekâ asistanı parça
yerleştirir, kablo çeker, Arduino kodu yazıp yükler ve devreyi test eder; hepsi senin baktığın pencerede olur.

### En kolayı: Yapay zekâ bağla penceresi

Araç çubuğunda **Yapay zekâ bağla** (fiş simgesi) düğmesine tıkla.

![Yapay zekâ bağla penceresi](docs/images/connect.png)

Pencerede şunlar var:

- **Claude Code'u bağla:** tek tık. [Claude Code](https://claude.com/claude-code) kuruluysa `claude mcp add` komutunu senin
  yerine çalıştırır (tüm projelerin için).
- **Claude Desktop'a ekle:** Circuitelier'i Claude Desktop'ın ayar dosyasına yazar, eskisinin `.bak` yedeğini saklar. Sonra
  **Claude Desktop'ı tamamen kapat** (sistem tepsisindeki simgesine sağ tık → Çık) ve yeniden aç.

Pencere aşağıdaki komutları ve ayarları da kopyalanmaya hazır gösterir.

### Claude Code, elle

Circuitelier açıkken bir terminalde bir kez şunu çalıştır:

```
claude mcp add --transport http circuitelier http://127.0.0.1:7878/mcp
```

Yalnızca bu klasörde değil, her projede kullanmak için `--scope user` ekle.

### Claude Desktop, elle

Claude Desktop'ta **Settings → Developer → Edit Config**'i aç ve Circuitelier'i `mcpServers` altına ekle (exe'nin gerçek
yolunu, ters bölüleri ikiler hâlinde yaz):

```json
{
  "mcpServers": {
    "circuitelier": {
      "command": "C:\\yol\\circuitelier.exe",
      "args": ["--mcp"]
    }
  }
}
```

Kaydet, sonra Claude Desktop'ı tamamen kapatıp yeniden aç.

`--mcp` ile exe bir stdio MCP sunucusu gibi çalışır: Circuitelier penceresi açık değilse açar ve her şeyi ona iletir. Böylece
sen ve Claude hep aynı devreye bakarsınız.

### Diğer uygulamalar (Cursor, VS Code, Windsurf...)

| Uygulamanın desteklediği | Kullan |
|---|---|
| HTTP sunucuları (Streamable HTTP) | adres `http://127.0.0.1:7878/mcp` (Circuitelier açık olmalı) |
| Komutla başlatılan sunucular (stdio) | komut `C:\yol\circuitelier.exe`, argüman `--mcp` |

Sunucu yalnızca `127.0.0.1` adresini dinler, yani sadece bu bilgisayardan erişilebilir. Başka bir port için
`CIRCUITELIER_MCP_PORT` ortam değişkenini ayarla (eski `DEVRE_MCP_PORT` da hâlâ çalışır).

### Şunları dene

- "Bana 4 bitlik bir sayaç yap ve doğruluk tablosuyla test et."
- "Breadboard üzerinde Arduino'lu bir trafik lambası tasarla, ben kurmadan önce devreyi denetle."
- "Butonla açılıp kapanan, potla hızı ayarlanan bir fan yap, durumu LCD'de yazsın."

Claude parçaları yerleştirir, kabloları bağlar, sonucu test eder. Sen de hepsini ekranda izlersin.

### Sorun giderme

| Sorun | Çözüm |
|---|---|
| "Server not found" / bağlanamıyor (HTTP) | HTTP adresiyle bağlanırken Circuitelier açık olmalı. Aç, sonra tekrar dene. |
| Claude Desktop'ta Circuitelier görünmüyor | Claude Desktop'ı sistem tepsisinden tamamen kapat (pencereyi kapatmak yetmez) ve yeniden aç. Ayardaki exe yolunu kontrol et. |
| 7878 portu kullanımda | `CIRCUITELIER_MCP_PORT` ile başka bir port seç ve uygulamadaki adreste de aynı portu kullan (`http://127.0.0.1:<port>/mcp`). |

## Dosyaların nerede

Her şey `Belgeler\Circuitelier\` (`Documents\Circuitelier\`) klasöründe durur:

| Yol | İçerik |
|---|---|
| `Projects\` | projelerin (kendiliğinden kaydedilir) |
| `Blocks\` | yeniden kullanılabilir blokların |
| `Trash\` | silinen projeler ve bloklar (geri almak için buradan taşı) |
| `settings.json` | tema, dil ve diğer ayarlar |

Eski Türkçe sürümü (Devre Atölyesi) kullandıysan, `Belgeler\Devre Atölyesi` klasöründeki kitaplığın ilk açılışta kendiliğinden
yeni klasöre kopyalanır (`Projeler` → `Projects`, `Bloklar` → `Blocks`, `Silinenler` → `Trash`, `ayarlar.json` →
`settings.json`). Eski klasöre dokunulmaz.

Kitaplığı başka bir yerde tutmak için `CIRCUITELIER_LIBRARY` ortam değişkenine bir klasör yaz.

## Diller

Arayüz İngilizce, Türkçe, Almanca, İspanyolca, Fransızca ve Portekizce olarak kullanılabilir. Circuitelier sistem dilinde açılır
(bunlardan biri değilse İngilizce). Değiştirmek için araç çubuğundaki **dünya** simgeli düğmeye tıkla; seçim hatırlanır.

### Çeviriye yardım et

Çeviriler `i18n/<dil>.json` dosyalarındadır (ör. `i18n/tr.json`). Her kaydın anahtarı, kaynak koddaki İngilizce metnin aynısıdır;
değeri çevirisidir:

```json
{ "Connect AI": "Yapay zekâ bağla" }
```

Eksikleri bir yardımcı betik bulur:

```
python tools/i18n.py check          # her dil için eksik / kullanılmayan metinler
python tools/i18n.py check de       # yalnızca Almanca
python tools/i18n.py template de    # eksik metinleri i18n/de.missing.json dosyasına yazar
python tools/i18n.py merge de       # doldurulmuş i18n/de.missing.json'ı i18n/de.json'a ekler
```

Çeviride `{name}` gibi yer tutucuları olduğu gibi bırak. Çevrilmemiş metinler İngilizce görünür.

## Kaynaktan derlemek

1. Rust'ı [rustup](https://rustup.rs) ile kur.
2. Depo klasöründe şunu çalıştır:

   ```
   cargo build --release
   ```

3. Exe `target/release/circuitelier.exe` konumundadır.

Örneklerin bulunması için programı depo kök klasöründen çalıştır (ör. `cargo run --release`) ya da `examples/` klasörünü exe'nin
yanına kopyala.

## Neler var

- **Gerçek elektrik (akım) katmanı:** pil, anahtar, buton, ampul, direnç, LED, diyot, röle, voltmetre, ampermetre.
  Akım ancak devre kapalıysa (pilin + ucundan çıkıp - ucuna dönüyorsa) akar. Gerilim ve akımlar Ohm ve Kirchhoff
  yasalarıyla hesaplanır: ampul gücüne göre parlar, dirençsiz LED yanar, kısa devre uyarı verir. Akan akım kablolarda
  hareket eden noktalarla görünür. Elektrik ile mantık arasında köprü: *gerilim sensörü* (elektrik → 0/1) ve
  *elektronik anahtar* (0/1 → elektrik)
- **Otomatik kablo yönlendirme:** kablolar parçaların içinden geçmez, farklı sinyaller aynı hattı paylaşmaz
  (sadece dik kesişir). Aynı sinyalin kolları ortak gövdeden ayrılır ve birleştikleri yere ● bağlantı noktası konur.
  Nokta yoksa kablolar bağlı değildir, sadece üst üste geçer
- **Şema sembolleri:** kapılar, transistörler, pil, direnç, ampul gibi parçalar gerçek devre şemalarındaki standart
  sembolleriyle, kutusuz çizilir. Yalnızca entegre devreler (RAM, ALU, sayaç...) kutu olarak görünür
- **Parçalar (72 hazır bileşen):**
  - *Elektrik:* pil, anahtar, buton, ampul, direnç, LED (4 renk), diyot, röle, voltmetre, ampermetre, gerilim sensörü, elektronik anahtar,
    breadboard, potansiyometre, ışık sensörü (LDR), RGB LED, 7 segment gösterge, buzzer, DC motor, servo motor, NPN transistör, tuş takımı 4x4
  - *Mikrodenetleyici ve ekranlar:* Arduino Uno, LCD 16x2, LCD 16x2 (I2C), OLED 128x64
  - *Mantık temel:* güç kaynağı (1), anahtar, buton, lamba, saat
  - *Transistörler:* NPN, PNP
  - *Mantık kapıları:* BUF, NOT, AND, OR, NAND, NOR, XOR, XNOR, AND3, OR3, geciktirici
  - *Hafıza:* SR mandal, D / JK / T flip-flop, 4 ve 8 bit register, 4 bit sayaç, kaydırmalı register, RAM 16×4, ROM 16×8
  - *Aritmetik:* yarım/tam toplayıcı, 4 bit toplayıcı, karşılaştırıcı, 4 bit ALU (topla, çıkar, VE, VEYA)
  - *Yönlendirme:* MUX 2:1 ve 4:1, DEMUX 1:4, kod çözücü 2→4 ve 3→8, öncelikli kodlayıcı
  - *Giriş/Çıkış:* sayı girişi (0-F), rastgele, giriş/çıkış pini, hex gösterge, sayı göstergesi (0-255), 7 segment
  - Çok bitli pinlerde 0 numaralı bit (D0, A0, Q0) en düşük bittir. Saatli parçalar CLK'nin yükselen kenarında çalışır
- **Simülasyon:** her temel eleman 1 tick gecikmeli, bu yüzden mandal, flip-flop ve osilatör kurulabilir. Hız ayarlanabilir, adım adım da ilerletilebilir
- **Kendi bileşenin:** "+ Yeni bileşen" ile içine giriş/çıkış pinleri koyarsın, sonra ana devrede tek parça gibi kullanırsın. Bileşenler iç içe kullanılabilir
- **Projeler:** projeler kendiliğinden kaydedilir; galeriden açılır (aşağıya bak). Geri al/yinele vardır
- **MCP sunucusu:** uygulama açıkken `http://127.0.0.1:7878/mcp` adresinde çalışır (sadece bu bilgisayardan erişilebilir).
  Bkz. [Yapay zekâ bağlamak](#yapay-zekâ-bağlamak)

### Örnekler

Örnekler `examples/` klasöründedir ve proje galerisinin altında görünür. Arayüz Türkçeyken adları Türkçe görünür.

| Örnek | Dosya | Ne gösterir |
|---|---|---|
| Arduino Demo | `arduino-demo.json` | yanıp sönen LED, PWM ile nefes alan LED, mod butonu, seri monitörde analog okuma |
| Breadboard: First Circuit | `breadboard-first-circuit.json` | breadboard'da yanıp sönen LED, hızı potansiyometreden |
| DA-4 Processor | `da4-processor.json` | uygulamanın kendi parçalarıyla kurulmuş 4 bitlik işlemci |
| Displays | `displays.json` | potansiyometre gerilimini gösteren LCD ve OLED |
| Meteor Hunter | `meteor-hunter.json`, `meteor-hunter.ino` | küçük bir uzay oyunu |
| Music Box | `music-box.json`, `music-box.ino` | aynı anda üç ses çalan üç buzzer |
| Sensors and Motion | `sensors-and-motion.json` | potansiyometre, LDR, servo, RGB LED, motor, 7 segment, buzzer |
| Traffic Light | `traffic-light.json` | saat ve sayaç mantık kapılarını sürer, kapılar kırmızı, sarı ve yeşil LED'leri yakar |

## Arayüz

![Koyu tema: breadboard devresi, gerçek kablo renkleri](docs/images/ui-dark.png)

- **Araç çubuğu:** simgeli ve gruplu düğmeler. Simülasyon (çalıştır, adım, sıfırla, hız), düzenleme (geri al, yinele, temizle),
  görünüm (sığdır, denetle, ses); ayrıca **Yapay zekâ bağla**, dil (dünya simgesi) ve yardım. Her düğmenin üzerine gelince ne yaptığı yazar.
- **Koyu / açık tema:** sağ üstteki güneş/ay düğmesi. Seçim hatırlanır.
- **Sol panel:**
  - Üstte arama kutusu (Ctrl+F). Hem İngilizce adlarda hem arayüz dilindeki adlarda arar. Türkçe harf farkı önemsizdir:
    "isik" yazınca "Işık sensörü" bulunur. Enter ilk sonucu seçer.
  - Son kullanılan 8 parça simge olarak durur.
  - Parçanın üzerine gelince önizleme kartı açılır: büyük simge, uçları, açıklaması.
  - Parçayı tıklayıp tuvale tıklayabilir ya da doğrudan **tuvale sürükleyip bırakabilirsin**. Bloklar da sürüklenir.
- **Sağ panel:**
  - Seçili parçanın simgesi ve adı, etiketi, ayarları ve ölçümleri iki sütunlu düzende.
  - Arduino kodu **renkli** gösterilir: anahtar sözcükler, türler, fonksiyonlar, sabitler, sayılar, yazılar ve yorumlar ayrı renkte. Satır numaraları vardır. Derleme hatası verirse hatalı satır kırmızıyla işaretlenir. DA-4 assembly'si de renklidir.
- **Tuval:**
  - **Gerçek kablo renkleri:** toprak (GND) siyah, besleme (5V, +) kırmızı, sinyaller sarı, yeşil, mavi, turuncu... Aynı Arduino pinine giden kablolar aynı renktedir. Gerçekte kurarken aynı renkleri kullanırsan karışmaz. Kapatınca kablolar eskisi gibi akım geçince maviye döner (sağ tık menüsünde).
  - Kablonun üzerine gelince nereden nereye gittiği, gerilimi ve akımı görünür.
  - **Sağ tık menüsü:** parçada döndür, kopyala, çoğalt, blok olarak kaydet, sil; kabloda sil; boş yerde yapıştır, hepsini seç, sığdır.
  - **Kopyala / yapıştır:** Ctrl+C, Ctrl+X, Ctrl+V (farenin olduğu yere), Ctrl+D çoğalt, Ctrl+A hepsini seç. Seçili parçalar aralarındaki kablolarla birlikte kopyalanır.
  - Sağ altta yakınlaştırma düğmeleri (−, %, +, sığdır) ve devre ekrana sığmadığında **mini harita** (tıkla ya da sürükle).

![Açık tema: renkli Arduino kodu](docs/images/ui-light.png)

## Projelerim ve bloklar

Her şey **Belgeler\Circuitelier** klasöründe durur (bkz. [Dosyaların nerede](#dosyaların-nerede)).

### Proje galerisi

Uygulama açılınca (ve üst çubuktaki **Projelerim** düğmesiyle) galeri gelir.

- **Kartlar:** Her projenin küçük devre resmi, adı, son düzenleme zamanı ve parça sayısı görünür. Tıklayınca açılır.
- **Sağ tık:** yeniden adlandır, kopyasını oluştur, sil.
  - Silinen proje `Trash` klasörüne taşınır, oradan geri alınabilir.
- **Otomatik kayıt:** Proje her değişiklikten yaklaşık bir saniye sonra kendiliğinden kaydedilir. Durum çubuğunun sağında projenin adı ve "✔ kaydedildi" görünür.
- **Yeni proje:** Adsız başlanan bir devre ilk değişiklikte "Yeni proje" olarak kaydedilir. **Temizle** yeni bir proje başlatır; eski proje dosyasında olduğu gibi kalır.
- **Örnekler:** Galerinin altındadır. Açılan örnek değiştirildiği anda projelerine kopyalanır; asıl örnek bozulmaz.
- **Dosya menüsü:**
  - **Farklı kaydet…** projeyi bilgisayarda istediğin yere `.json` olarak kaydeder.
  - **Dosyadan aç…** böyle bir dosyayı açar. Bu dosyalar otomatik kaydedilmez, Ctrl+S ile kaydedilir.

### Bloklar (Bloklarım)

Blok, her projede yeniden kullanılabilen bir parça grubudur: dirençli LED, 3 buzzerlı ses bloğu, motor sürücüsü gibi.

- **Kaydetmek:**
  1. Tuvalde parçaları seç (sürükleyerek kutu çiz).
  2. Sol panelde **+ Seçimi blok olarak kaydet**'e bas, ad ve açıklama ver.
  3. Seçim bir Arduino'ya bağlıysa **Arduino kodunu da sakla** işaretlenebilir.
- **Kullanmak:**
  1. Sol panelde **Bloklarım** altından bloğu seç.
  2. Tuvalde bir yere tıkla. Yerleştirmeden önce bloğun yarı saydam önizlemesi görünür.
- **Dış bağlantılar:**
  - Seçimin dışına giden kablolar (ör. Arduino'nun D10 ya da GND pinine) blokla birlikte hatırlanır.
  - Blok, içinde tek bir Arduino olan bir projeye konunca aynı pinlere kendiliğinden bağlanır.
  - Pin doluysa ya da devrede Arduino yoksa bağlanmayanlar durum çubuğunda yazar.
- **Kod:** Bloğun kodu varsa yerleştirince bir pencerede görünür. Oradan panoya kopyalanabilir ya da tek tıkla Arduino'ya yüklenebilir.
- **Silmek:** Bloğa sağ tıkla, **Sil**. Blok `Trash` klasörüne taşınır.

"Bu projenin bileşenleri" ise mantık devresinden yapılan, pinli alt devrelerdir. Bunlar yalnızca o projeye aittir; başka projede kullanmak için seçip blok olarak kaydet.

### Yapay zekâ ile

Claude da bunları kullanır:

| Araç | Ne yapar |
|---|---|
| `new_project` | Yeni bir tasarıma adıyla başlar. |
| `list_projects` / `open_project` | Eski işleri ve örnekleri listeler, açar. |
| `save_project` | `name` verilirse Projelerim'e o adla kaydeder, `path` verilirse dışa aktarır. |
| `list_blocks` / `add_block` | Kitaplıktaki blokları listeler, yerleştirir. |
| `save_block` | Yaptığı parçaları blok olarak saklar. |

![Proje galerisi](docs/images/gallery.png)

## Kendi işlemcin: DA-4 ve assembly

`examples/da4-processor.json` tamamen uygulamadaki parçalardan kurulmuş 4 bitlik bir işlemcidir:
program sayacı (PC), ROM, komut çözücü (KONTROL), ALU, A yazmacı, RAM, bayraklar (C, Z) ve çıkış.
Her parça özel bileşen olduğu için "düzenle" ile içine girip nasıl çalıştığını görebilirsin.

ROM'u seç, sağ paneldeki **Assembly** kutusuna kodunu yaz ve **Derle → ROM**'a bas. Çalışırken ROM'un
üstünde o an yürütülen komut görünür (örn. `► ADD 1`).

| Kod | Komut | Anlamı |
|---|---|---|
| 0 | `NOP` | hiçbir şey |
| 1 | `ST n` | RAM[n] ← A |
| 2 | `LDI n` | A ← n |
| 3 | `LD n` | A ← RAM[n] |
| 4 | `ADDI n` | A ← A + n (C, Z) |
| 5 | `ADD n` | A ← A + RAM[n] (C, Z) |
| 6 | `SUBI n` | A ← A − n (C = ödünç yok, Z) |
| 7 | `SUB n` | A ← A − RAM[n] |
| 8 | `OUT` | ÇIKIŞ ← A |
| 9 | `JMP n` | n adresine atla |
| A / B | `JC n` / `JZ n` | C=1 / Z=1 ise atla |
| C | `HLT` | dur |
| D / E | `JNZ n` / `JNC n` | Z=0 / C=0 ise atla |

Etiketler (`dongu:`), `;` yorumları, `0x0C` / `0b1100` sayıları ve `.db` ham baytları desteklenir.
Program en fazla 16 bayt, veri 16 × 4 bit. Örnek: Fibonacci (1 2 3 5 8 13, taşınca durur).

![DA-4 işlemci](docs/images/da4-processor.gif)

## Arduino Uno

"Mikrodenetleyici" kategorisindeki **Arduino Uno**, gerçek bir ATmega328P gibi çalışır. Gerçek
derleyiciyle derlenmiş programı komut komut, 16 MHz'de ve gerçek zamanlı yürütür:

- `digitalWrite` / `digitalRead`, `INPUT_PULLUP`
- `analogWrite` (PWM: 3, 5, 6, 9, 10, 11)
- `analogRead` (A0–A5, 10 bit)
- `millis` / `delay` / `micros`
- `Serial` (seri monitör)
- kesmeler (`attachInterrupt`, zamanlayıcılar)

Pinler elektrik katmanına bağlıdır ve fiziği gerçek karttaki gibi davranır:

- **Çıkış pini:** GND'ye göre ~25 Ω iç dirençli bir 5 V kaynağıdır.
- **Akım sınırı:** Pinden 40 mA'den fazla çekilirse uyarı verir. Direnç koymayı unutma.
- **PWM'deki LED:** Parlaklığı doluluk oranıyla orantılıdır. Çözücü PWM periyodunu fazlara bölüp ortalar.
- **Kart sınırı:** Akımın döngüsü kartın GND'sinde kapanmalıdır.

Karta tıkla. Sağ panelde şunlar var:

- **Kod editörü:** Dil olarak **Arduino C++** ya da **AVR Assembly** seçilebilir.
- **▶ Derle ve Yükle:** Derleme birkaç saniye sürer.
- **RESET** düğmesi.
- **Seri Monitör:** Kartın yazdıklarını gösterir; karta metin de gönderebilirsin.
- **Pin tablosu:** Her pinin gerilimini ve akımını gösterir.

Derleme için bilgisayarda **Arduino IDE 2** kurulu olmalı. İçindeki `arduino-cli` otomatik bulunur;
başka bir yerdeyse yolunu `CIRCUITELIER_ARDUINO_CLI` ortam değişkenine yaz. Derlenmiş program proje
dosyasına kaydedilir, açarken yeniden derleme gerekmez.

Örnek: `examples/arduino-demo.json`. Kırmızı LED yanıp söner, yeşil LED PWM ile nefes alır,
MOD butonu modu değiştirir, A0 gerilim bölücüyü okuyup seri monitöre yazar.

![Arduino Demo](docs/images/arduino-demo.png)

Yapay zeka da MCP üzerinden kod yazıp yükleyebilir:

- `upload_sketch`: Kodu derler ve karta yükler.
- `serial`: Seri porttan okur ve yazar.
- `select`: Kullanıcıya ekranda bir parçayı gösterir.
- `get_circuit`: Pin durumlarını da döndürür.

### EEPROM (kalıcı bellek)

Kartın 1 KB EEPROM'u gerçekteki gibi çalışır. Rekor, ayar, sayaç gibi kapanınca kaybolmaması
gereken şeyler buraya yazılır.

```cpp
#include <EEPROM.h>
int rekor;
EEPROM.get(0, rekor);   // oku (yeni çipte her bayt 0xFF)
EEPROM.put(0, rekor);   // yaz (yalnızca değişen baytları yazar)
```

- **Kalıcıdır:** RESET'te, yeni kod yüklemede ve program kapanıp açılınca silinmez.
  - Proje dosyasına kendiliğinden yazılır. Yeni bir devrede önce projeyi bir kez kaydetmek yeterli.
- **Gerçek zamanlama:** Bir bayt yazmak 3.4 ms sürer. Arka arkaya yazmada işlemci bir önceki yazmanın bitmesini bekler.
- **Yıpranma:** Sağ panel toplam yazma sayısını ve en çok yazılan hücreyi gösterir.
  - Gerçek bir hücrenin ömrü yaklaşık 100.000 yazmadır.
  - Bu yüzden her döngüde değil, yalnızca değer değişince yazmak gerekir (`EEPROM.put` / `update`).
- **Sil:** Sağ paneldeki düğme tüm baytları 0xFF yapar, yeni çip gibi.
- **MCP:**
  - `get_circuit` EEPROM'un dolu kısmını ve yazma sayılarını verir.
  - `update_component {erase_eeprom: true}` EEPROM'u siler.

## Breadboard

Gerçek lehimsiz deney tahtası gibi çalışır:

- **Şeritler:** Aynı sütundaki a–e delikleri birbirine bağlıdır, f–j delikleri de. Ortadaki kanal ikisini ayırır.
- **Raylar:** Üstteki ve alttaki + / − rayları boydan boya bağlıdır.
- **Takma:** Bir parçayı bacakları deliklere gelecek şekilde tahtanın üstüne koy. Kablo gerekmeden bağlanır.
- **Atlama kablosu:** Arduino pininden bir deliğe normal kablo çek.
- **Görsel ipuçları:** Bir şey takılı şeritler yeşil yanar. Bir deliğin üstüne gelince bağlı olduğu şerit sarı olur; adı ve gerilimi görünür.
- **Taşıma:** Tahtayı taşıyınca üstündeki parçalar da birlikte gelir.

Örnek: `examples/breadboard-first-circuit.json`. D13 → 220 Ω → LED yanıp söner. Potansiyometre hızını ayarlar, buton durdurup başlatır.

![Breadboard: ilk devre](docs/images/breadboard-first-circuit.png)

Yapay zeka parçayı doğrudan bir deliğe takabilir: `build` içinde `"at": "bb.a5"`.

## Sensörler ve hareket

Arduino'ya bağlanabilen gerçek parçalar:

| Parça | Uçlar | Nasıl çalışır |
|---|---|---|
| Potansiyometre | 1, W, 2 | Ayarlı direnç. 1 → 5V, 2 → GND, W → analog pin. Üzerinde tekerleği çevir. |
| Işık sensörü (LDR) | 1, 2 | Karanlıkta ~1 MΩ, aydınlıkta ~1 kΩ. 10 kΩ ile bölücü kur. Işığı tekerlekle ayarla. |
| RGB LED | R, G, B, K | Ortak katot. Her renge ayrı direnç. Renkler karışır. |
| 7 segment | a–g, dp, COM | Gerçek LED gösterge (ortak katot). Her segmente 220 Ω. |
| Buzzer | +, − | Akım geçince öter. `tone(pin, Hz)` ile notayı gösterir. |
| DC motor | 1, 2 | ~20 Ω, 200 mA çeker. Pinle değil, transistörle sür. Hız ve yön akıma bağlı. |
| Servo | SIG, V+, GND | 20 ms'de bir 544–2400 µs darbe → 0–180°. Darbe genişliği gerçekten ölçülür. |
| NPN transistör | C, B, E | β = 100. Baz akımı küçükken kesim, büyükken doyum. |

Örnek: `examples/sensors-and-motion.json`.

- Ayar düğmesi servoyu döndürür ve 7 segmentte 0–9 gösterir.
- Işık sensörü RGB LED'in rengini ve motorun hızını belirler.
- Buzzer her iki saniyede ayara göre bir nota çalar.
- Motor bir transistör ile sürülür ve koruma diyotu vardır.

![Sensörler ve hareket](docs/images/sensors-and-motion.gif)

## Ekranlar (LCD ve OLED)

"Mikrodenetleyici" kategorisinde üç ekran var. Gerçek çiplerin komutlarını çözerler, bu yüzden Arduino'nun
gerçek kütüphaneleriyle yazılan kod aynen çalışır. Aynı kod gerçek kartta da çalışır.

| Ekran | Uçlar | Kod |
|---|---|---|
| LCD 16x2 | VSS VDD V0 RS RW E D0–D7 A K (16 pin) | `LiquidCrystal lcd(rs, e, d4, d5, d6, d7);` |
| LCD 16x2 (I2C) | GND VCC SDA SCL | `LiquidCrystal_I2C lcd(0x27, 16, 2);` |
| OLED 128x64 | GND VCC SCL SDA | `Adafruit_SSD1306 oled(128, 64, &Wire, -1);` |

- **LCD 16x2:** HD44780 çipi gibi çalışır.
  - 4 bit ve 8 bit modu, imleç, yanıp sönme ve kaydırma desteklenir.
  - `createChar` ile 8 özel karakter tanımlanabilir.
  - Arka ışık A–K uçlarından beslenir.
  - Gerçek çipteki gibi, `createChar`'dan sonra yazmadan önce `setCursor` ya da `clear` gerekir.
  - Gerçek LCD'nin sorunlarını da aynı sebeplerle yaşar (aşağıdaki tabloya bak).
- **I2C ekranlar:** SDA → A4, SCL → A5 bağlanır (Uno'nun I2C pinleri).
  - İki ekran aynı hatta bağlanabilir.
  - Adresler: LCD 0x27 (ya da 0x3F), OLED 0x3C (ya da 0x3D). Sağ panelden değiştirilir.
  - Yanlış adres yazılırsa ekran cevap vermez, gerçek kartta olduğu gibi.
- **OLED:** SSD1306 çipi gibi çalışır. Renk olarak beyaz, mavi ya da sarı-mavi seçilebilir.
- **Kütüphaneler:**
  - `LiquidCrystal` ve `LiquidCrystal_I2C` bilgisayarda kurulu olanlardır.
  - **Gerçek kütüphaneler kullanılır:** Adafruit SSD1306 + GFX, Keypad ve Servo kuruluysa derleyici onları kullanır.
    - Kurmak için Arduino IDE'de Kütüphane Yöneticisi'ni kullan, ya da: `arduino-cli lib install "Adafruit SSD1306" "Keypad"`.
    - Servo Arduino IDE ile birlikte gelir; program IDE'nin kütüphane klasörünü de derleyiciye gösterir.
  - **Yedekler:** Kurulu olmayanların yerine programla gelen küçük sürümler kullanılır (`libs/` klasörü).
    - Aynı arayüzle yazılmışlardır, kod değişmeden derlenir.
  - **Derleme mesajı:** hangi kütüphanenin kullanıldığını yazar. Yedek kullanıldıysa "(yedek)" der.
  - Gerçek kütüphanelerin hepsi emülatörde denendi; ekran örneği ve Meteor Avcısı onlarla çalışıyor.
- **MCP okumaları:**
  - LCD: iki satırlık metni verir (`lines`).
  - OLED: yanan piksel sayısını ve kaba bir görüntüyü verir (`image`).
  - Yapay zekâ ekranda ne yazdığını böylece okuyabilir.

Örnek: `examples/displays.json`. Potansiyometrenin gerilimi iki ekranda görünür:

- LCD'de sayı ve dolan bir çubuk.
- OLED'de büyük sayı ve kayan bir grafik.

![Ekranlar](docs/images/displays.gif)

### LCD neden saçmalar?

LCD'nin içindeki HD44780 çipi ve ekran camı gerçekteki gibi davranır. Gerçek bir LCD'de görülen her
garip görüntü burada da aynı sebepten çıkar:

| Görüntü | Sebep | Çözüm |
|---|---|---|
| Hiçbir şey görünmüyor (arka ışık yanıyor) | V0 boşta: kontrast gerilimi (VDD − V0) çok düşük | V0'ı 10 kΩ potun orta ucuna bağla, çevir |
| Yazı var ama boş hücreler koyu kutucuk | V0 doğrudan GND'de: kontrast çok yüksek | Pot ya da ~1 kΩ ile GND |
| Üst satırda 16 dolu kutu, alt satır boş | Çip hiç başlatılmadı (açılışta tek satır modunda) | E/RS kablolarını kontrol et, `lcd.begin(16, 2)` |
| Hiç yazı gelmiyor | RW boşta: içteki pull-up çipi okuma moduna alır | RW'yi GND'ye bağla |
| Yanlış harfler, katakana, ¥, → | Veri kabloları yanlış sırada ya da biri kopuk (boştaki uç 1 okunur) | D4–D7 sırasını kontrol et |
| Yazının yarısı kayık / bozuk | Komut çip meşgulken geldi (37 µs, temizleme 1.52 ms) ya da açılıştan sonraki ilk 15 ms'de | Komutlar arasında bekle, sağ panel kaybolan komutları sayar |
| Arka ışık soluk | A ucundaki akım az (direnç büyük ya da PWM düşük) | ~220 Ω, `analogWrite` ile ayarlanır |

- **Kontrast:** I2C kartında kontrast trimpotu vardır. Sağ panelden ayarlanır.
- **Karakter ROM'u:** gerçek çipteki gibi ASCII'ye ek olarak Japonca katakana, Yunan harfleri ve semboller de bulunur.
  - Örneğin `lcd.write(0xE4)` → µ, `lcd.write(223)` → derece işareti.

## Tuş takımı ve klavye

**Tuş takımı 4x4**, 16 tuşlu bir membran tuş takımıdır. Bir tuşa basınca o tuşun satır teli (R1–R4) sütun teline
(C1–C4) değer. Arduino, sütunları sırayla LOW yapıp satırları okuyarak hangi tuşun basılı olduğunu bulur. Bu tarama
mikrosaniyeler içinde olur ve burada da gerçekten yapılır.

```cpp
#include <Keypad.h>
char tuslar[4][4] = {{'1','2','3','A'}, {'4','5','6','B'}, {'7','8','9','C'}, {'*','0','#','D'}};
byte satir[4] = {9, 8, 7, 6}, sutun[4] = {5, 4, 3, 2};
Keypad tus = Keypad(makeKeymap(tuslar), satir, sutun, 4, 4);
char k = tus.getKey();   // yeni basılan tuş (yoksa 0)
```

- **Tuşlara basma:**
  - Fareyle tuşa tıklanır.
  - Bilgisayar klavyesinde **0–9, A–D, \* ve #** tuşlarıyla basılır, basılı tutulabilir.
  - Basılı tutulan tuşlar `getKeys()` ile okunur (durumlar: PRESSED, HOLD).
- **Butona klavye tuşu atama:**
  - Sağ panelde "Klavye tuşu" düğmesine tıkla, sonra bir tuşa bas (ok tuşları, Boşluk, harfler).
  - Simülasyon çalışırken o tuş butonu basar. Oyunlar için kullanışlıdır.

## Gerçek ses

Buzzer'lar bilgisayarın hoparlöründen **gerçekten duyulur**.

- **Arduino pinine doğrudan bağlı buzzer:** pinin her açılıp kapanma anı kaydedilip aynen çalınır.
  - `tone()` melodileri, kayan sesler, çok kısa bipler ve `digitalWrite` ile elle yapılan sesler gerçek kartta nasılsa öyle duyulur.
  - Sabit HIGH'ta 2300 Hz öter (aktif buzzer gibi).
- **Başka şekilde sürülen buzzer** (örneğin transistörle): ölçülen frekansta çalar.
- **Ne zaman çalar:** ses yalnızca simülasyon çalışırken çıkar.
- **Ses düğmesi (üst çubuk):** tıklayınca ses açılır/kapanır. Üzerindeyken fare tekerleği sesi ayarlar.

## Oyun: Meteor Avcısı

`examples/meteor-hunter.json` (kodu ayrıca `examples/meteor-hunter.ino`):

- **Parçalar:** Arduino, OLED, I2C LCD, tuş takımı ve buzzer ile yazılmış küçük bir uzay oyunu.
- **Oynanış:** gemiyle meteorları vurursun. Küçük meteorlar daha çok puan verir. Her 150 puanda seviye
  atlarsın ve meteorlar hızlanır. 3 canın var.
- **Kontroller:** **2** yukarı, **8** aşağı, **5** ateş (basılı tut), **\*** başla / duraklat. Hepsi bilgisayar klavyesinden basılabilir.
- **Rekor:** oyun bitince EEPROM'a yazılır. Program kapanıp açılınca da kalır.
  - Başlık ekranında **D**'yi 2 saniye basılı tutmak rekoru siler.
- **OLED:** oyun alanı. Üst sarı şeritte skor ve canlar var.
- **LCD:** skor, seviye, rekor ve özel karakterle çizilmiş kalpler.
- **Buzzer:** atış, patlama, vurulma, seviye atlama ve oyun sonu sesleri. Sesler oyunu durdurmadan arka planda çalar.

![Meteor Avcısı](docs/images/meteor-hunter.png)

### Örnek: Müzik Kutusu (3 buzzer, 3 ses)

`examples/music-box.json` (kodu ayrıca `examples/music-box.ino`). Üç buzzer aynı anda melodi, armoni ve bası çalar.

- **Neden `tone()` değil:** `tone()` aynı anda yalnızca bir pinde ses üretir. Burada ses Timer2 kesmesiyle, saniyede 16 000 kez üretilir: her buzzer'ın kendi faz sayacı vardır ve sayacın üst biti pine yazılır. Gerçek kartta da aynen çalışır.
- **Bağlantı:**
  - Buzzer'lar D10 (melodi), D11 (armoni) ve D12'ye (bas) bağlanır, her biri 100 Ω dirençle.
  - Tuş takımı D2–D9'a, I2C LCD A4/A5'e bağlanır.
  - D13'teki LED vuruşta yanar.
- **Piyano:**
  - 1–0 tuşları Do'dan bir üst oktavın Mi'sine kadar çalar. `*` bir oktav aşağı, `#` bir oktav yukarı alır.
  - Aynı anda üç tuşa basınca akor çıkar; LCD adını yazar (ör. "Chord: A minor").
- **Şarkılar:**
  - A: Kanon (Pachelbel; ikinci ses iki ölçü sonra girer)
  - B: Neşeye Övgü
  - C: Minuet in G
  - D: Plevne Marşı
  - Aynı harfe tekrar basınca şarkı durur. LCD'de şarkının adı, ilerlemesi ve her sesin çaldığı nota görünür.
- **Tuş takımı hayaleti:** Diyotsuz matris klavyede bir dikdörtgenin üç köşesine (örneğin 1, 4, 6) basınca dördüncü köşe (3) de basılmış okunur. Emülatör bunu gerçekteki gibi taklit eder; La Do Mi için 6, 8, 0 gibi aynı satır/sütun dikdörtgenini oluşturmayan tuşlar kullan.
- **LCD:** ♪ işareti `createChar` ile çizilen özel bir karakterdir.

![Müzik Kutusu](docs/images/music-box.png)

## Kontroller

| Eylem | Nasıl |
|---|---|
| Parça yerleştir | Soldan seç, tuvale tıkla ya da tuvale sürükle (Esc / sağ tık: bırak) |
| Parça ara | Ctrl+F |
| Kablo çek | Bir pinden diğerine sürükle |
| Taşı / seç | Parçayı sürükle / boş yerde kutu çiz |
| Anahtarı aç-kapa | Tıkla (buton için basılı tut) |
| Döndür | R (seçili parçayı ya da yerleştirmeden önce) |
| Ölçüm gör | Elektrik parçasının üzerine gel (gerilim, akım, güç) |
| Sil | Delete ya da sağ tık → Sil |
| Sağ tık menüsü | Parçada, kabloda ya da boş yerde sağ tık |
| Kaydır / yakınlaştır | Sağ ya da orta tuşla sürükle / tekerlek / sağ alttaki düğmeler; F: tüm devreyi sığdır |
| Devreyi denetle | Araç çubuğunda **Denetle** |
| Potansiyometre / LDR ayarı | Üzerine gelip tekerleği çevir |
| Tuş takımı | Tuşa tıkla ya da klavyede 0–9, A–D, \*, # |
| Ses | Ses düğmesi: aç/kapat, üzerinde tekerlek: ses seviyesi |
| Bileşenin içine gir | Çift tıkla |
| Kısayollar | Ctrl+Z/Y geri al/yinele, Ctrl+C/X/V kopyala/kes/yapıştır, Ctrl+D çoğalt, Ctrl+A hepsini seç, Boşluk çalıştır/duraklat, Ctrl+S kaydet |
| Tema | Sağ üstteki güneş/ay düğmesi |
| Dil | Araç çubuğundaki dünya simgeli düğme |

## Arduino projesi tasarlatmak

Bir yapay zekâ bağladıktan sonra (bkz. [Yapay zekâ bağlamak](#yapay-zekâ-bağlamak)) "Butonla açılıp kapanan, potla hızı
ayarlanan bir fan yap, durumu LCD'de yazsın" gibi bir şey iste. Claude şu araçlarla çalışır:

| Araç | Ne yapar |
|---|---|
| `add_module` | Hazır bir yapı taşını doğru bağlantılarıyla ekler ve kodunu verir. Pin verilmezse uygun ve boş bir pin seçer. |
| `build` (x/y olmadan) | Diğer parçaları ekler; parçalar otomatik yerleşir. |
| `check_circuit` | Devreyi gerçek kurulumdan önce denetler (aşağıya bak). |
| `auto_layout` | Dağınık bir devreyi düzenler. |

- **Hazır modüller:**
  - LED (direnciyle), buton (INPUT_PULLUP), potansiyometre, LDR (bölücüsüyle), buzzer, servo.
  - RGB LED, DC motor (transistör + diyot), 7 segment, tuş takımı.
  - I2C LCD, OLED, paralel LCD (kontrast potu ve RW dahil).
- **Pin seçimi:** Motor ve RGB için PWM pini, pot ve LDR için analog pin seçilir.
  - Servo varsa D9/D10 PWM için kullanılmaz: Servo kütüphanesi Timer1'i alır, gerçek kartta orada `analogWrite` çalışmaz.
- **Otomatik yerleşim:**
  - Parçalar bağlı oldukları Arduino pininin hizasına dizilir: dijital pinlere bağlılar kartın üstüne, analog/I2C'ye bağlılar altına.
  - Direncin arkasındaki LED gibi parçalar bir dış sıraya geçer. Böylece kablolar kısa kalır, kesişmez.

## Devre denetimi

Üst çubuktaki **Denetle** düğmesi (ve yapay zekâ için `check_circuit`) devreyi deneyimli birinin
gözüyle kontrol eder. Bulunan her sorunun yanında nasıl düzeltileceği de yazar. Satıra tıklayınca ilgili parça seçilir.

- **Hata** (devre çalışmaz ya da bir şey yanar):
  - dirençsiz ya da fazla akım çeken LED, 40 mA'i aşan pin
  - doğrudan pine bağlı motor, pine bağlı servo gücü, dirençsiz transistör bazı
  - pilin − ucuyla Arduino GND'si arasında ortak toprak olmaması
  - I2C ekranın A4/A5 dışında ya da ters bağlanması, iki cihazın aynı I2C adresinde olması
  - LCD'de RW'nin boşta kalması
  - birbirine bağlı iki çıkış pini, kısa devre
- **Uyarı:**
  - pull-up'sız, boşta kalan buton girişi
  - 20 mA'i aşan pin
  - koruma diyotu olmayan motor
  - bölücü direnci olmayan LDR
  - V0'ı boşta LCD
  - USB'nin 500 mA sınırı, 5V'tan beslenen birden fazla servo
- **Bilgi:** bağlanmamış parçalar, program yüklenmemiş kart.

Akımlar ve pin modları simülasyondan ölçüldüğü için önce kodu yüklemek en doğru sonucu verir.

## Kod yapısı

- `src/main.rs`: giriş noktası (pencere ya da `--mcp` stdio köprüsü)
- `src/model.rs`: parça türleri, devre ve proje veri yapısı, pin yerleşimi
- `src/sim.rs`: simülasyon (devreyi düz net listesine açar, tick tick çalıştırır)
- `src/elec.rs`: elektrik çözücü (düğüm analizi, Gauss eliminasyonu, diyot/LED modeli, röle)
- `src/icons.rs`: kodla çizilen vektör ikonlar ve şema sembolleri
- `src/asm.rs`: DA-4 assembler'ı ve disassembler
- `src/avr.rs`: ATmega328P emülatörü (AVR komut seti, zamanlayıcılar, PWM, ADC, USART, I2C (TWI), EEPROM, kesmeler)
- `src/screen.rs`: ekran çipleri (HD44780 LCD, PCF8574 I2C kartı, SSD1306 OLED), kontrast modeli
- `src/font.rs`: LCD'nin 5x7 karakter ROM'u (ASCII, katakana, semboller)
- `src/audio.rs`: hoparlöre ses (Windows waveOut; buzzer'ın dalga biçimi)
- `src/arduino.rs`: arduino-cli ile C++ / assembly derleme
- `src/router.rs`: otomatik kablo yönlendirici (A*: parçalardan kaçınır, farklı sinyaller üst üste binmez)
- `src/engine.rs`: düzenleme işlemleri, geri alma, kaydetme (arayüz ve MCP ortak kullanır)
- `src/mcp.rs`: MCP sunucusu ve araçları
- `src/bridge.rs`: `--mcp` stdio köprüsü (gerekirse uygulamayı açar, mesajları HTTP adresine iletir)
- `src/check.rs`: devre denetimi (tasarım kuralları)
- `src/autolayout.rs`: otomatik yerleşim
- `src/modules.rs`: hazır modüller (bağlantılar ve kod parçaları)
- `src/library.rs`: Projelerim ve Bloklarım (dosyalar, otomatik kayıt yeri, blok yerleştirme, eski kitaplığın taşınması)
- `src/i18n.rs`: çeviriler, `t()` / `tf!`, dil ayarı
- `src/ui.rs`: görsel editör (egui)
- `src/ui/gallery.rs`: proje galerisi ve blok paneli
- `src/ui/theme.rs`: koyu ve açık tema, ayar dosyası (`settings.json`)
- `src/ui/toolbar.rs`: üst araç çubuğu ve çizilen simgeler
- `src/ui/palette.rs`: sol panel (arama, son kullanılanlar, önizleme, sürükle-bırak)
- `src/ui/code.rs`: renkli kod düzenleyici, satır numaraları, hatalı satır
- `src/ui/canvas_tools.rs`: kablo renkleri, sağ tık menüsü, kopyala/yapıştır, yakınlaştırma, mini harita
- `src/ui/connect.rs`: Yapay zekâ bağla penceresi
- `src/blink.hex`: yeni bir Arduino'nun başladığı derlenmiş varsayılan program (Blink)
- `libs/`: programla gelen uyumlu Arduino kütüphaneleri (grafik, OLED, Keypad, Servo)
- `i18n/*.json`: çeviriler (anahtar İngilizce metindir)
- `tools/i18n.py`: çeviri yardımcısı (`check`, `template`, `merge`)
- `examples/`: örnek projeler
- `docs/images/`: ekran görüntüleri

## Katkıda bulunmak

Hata bildirimleri, fikirler ve pull request'ler memnuniyetle karşılanır. Büyük değişiklikler için önce bir issue aç.

- Depo kök klasöründen `cargo run --release` ile derleyip çalıştır.
- Çeviri başlamak için kolay bir yoldur: bkz. [Çeviriye yardım et](#çeviriye-yardım-et).
- Koddaki kullanıcıya görünen metinler çevrilebilmeleri için İngilizce olarak `t("...")` / `tf!("...")` içine yazılır.

## Lisans

Circuitelier özgür yazılımdır; GNU Genel Kamu Lisansı sürüm 3 ya da sonrası (GPL-3.0-or-later) ile lisanslanmıştır. Bkz. [LICENSE](LICENSE).
