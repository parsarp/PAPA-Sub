# PAPA-Sub

[English](README.md) · [توضیحات انتشار](https://github.com/parsarp/PAPA-Sub/releases/tag/v0.1.0)

با PAPA-Sub در ویندوز و اوبونتو برای گفتار انگلیسی **زیرنویس انگلیسی** بسازید. مدل [TinyASR](https://github.com/dkaraush/tinyasr) روی پردازندهٔ دستگاه شما اجرا می‌شود. ویدیو و متن روی همان دستگاه می‌مانند.

## دانلود نسخهٔ ۰٫۱٫۰

[ویندوز ۱۰ و ۱۱ (EXE)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/PAPA-Sub-Windows-x64.exe) · [اوبونتو ۲۲٫۰۴ به بالا (DEB)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/PAPA-Sub-Ubuntu-amd64.deb) · [لینوکس (AppImage)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/PAPA-Sub-Linux-x86_64.AppImage) · [بررسی سلامت فایل‌ها (SHA-256)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/SHA256SUMS)

همهٔ بسته‌ها برای سیستم‌های x64 هستند. نصب‌کنندهٔ ویندوز امضای دیجیتال ندارد. در اوبونتو برای نصب خودکار وابستگی‌ها از DEB استفاده کنید. برای AppImage ابتدا [اسکریپت راه‌اندازی](scripts/setup-appimage.sh) را اجرا کنید و به فایل AppImage مجوز اجرا بدهید.

## شروع کار

۱. برای تغییر زبان رابط، بالای پنجره **فارسی** را بزنید. تغییر زبان رابط، زیرنویس را ترجمه نمی‌کند.

۲. با **دانلود مدل** حدود ۳۴ مگابایت داده دریافت کنید. بعد از این مرحله برنامه آفلاین کار می‌کند.

۳. ویدیوها یا پوشه را داخل صف رها کنید و **شروع پردازش** را بزنید. برنامه زیرپوشه‌ها را هم بررسی می‌کند و فایل SRT را کنار هر ویدیو می‌گذارد.

در تنظیمات می‌توانید زمان‌بندی و واژه‌نامه را تغییر دهید، خروجی VTT و TXT بگیرید یا نسخه‌ای جدا با زیرنویس قابل انتخاب بسازید. ویدیوی اصلی تغییر نمی‌کند. برنامه از SRT معتبر موجود استفاده می‌کند، پس ویدیوهای هم‌نام را در پوشه‌های جدا بگذارید.

## ساخت از سورس

نسخهٔ ۲۲٫۱۲ یا جدیدتر Node.js، نسخهٔ پایدار Rust و [پیش‌نیازهای Tauri 2](https://v2.tauri.app/start/prerequisites/) را نصب کنید. در اوبونتو FFmpeg را نصب کنید و در ویندوز اسکریپت `./scripts/windows-media.ps1` را در PowerShell اجرا کنید.

```sh
npm ci
npm run tauri -- build
```

[ساخت و آزمون بسته‌ها](.github/workflows/installers.yml) · [مجوز وابستگی‌ها](src-tauri/NOTICES.txt)
