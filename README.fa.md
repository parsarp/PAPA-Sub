# PAPA-Sub

[English](README.md) · [توضیحات انتشار](https://github.com/parsarp/PAPA-Sub/releases/tag/v0.2.0) · [نتایج آزمون‌ها](https://github.com/parsarp/PAPA-Sub/actions/runs/52756230744)

با [TinyASR](https://github.com/dkaraush/tinyasr) از گفتار انگلیسی زیرنویس بسازید و با **MiLMMT** آن را به فارسی ترجمه کنید. بعد از دانلود مدل‌ها، پردازش آفلاین است و ویدیو و متن روی دستگاه شما می‌مانند.

## دانلود نسخهٔ ۰٫۲٫۰

[ویندوز ۱۰ و ۱۱ (EXE، ۱۱۳ مگابایت)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/PAPA-Sub-Windows-x64.exe) · [اوبونتو ۲۲٫۰۴ به بالا (DEB، ۶۹ مگابایت)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/PAPA-Sub-Ubuntu-amd64.deb) · [لینوکس (AppImage، ۷۱۲ مگابایت)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/PAPA-Sub-Linux-x86_64.AppImage) · [بررسی سلامت فایل‌ها (SHA-256)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/SHA256SUMS)

همهٔ بسته‌ها برای سیستم‌های x64 هستند. نصب‌کنندهٔ ویندوز امضای دیجیتال ندارد. در اوبونتو برای نصب خودکار وابستگی‌ها از DEB استفاده کنید. برای AppImage ابتدا [اسکریپت راه‌اندازی](scripts/setup-appimage.sh) را اجرا کنید و به فایل AppImage مجوز اجرا بدهید.

## شروع کار

- **ویدیو** — مدل TinyASR را یک‌بار دانلود کنید (حدود ۳۴ مگابایت). ویدیوها یا پوشه را به صف بکشید. اگر ترجمه هم می‌خواهید، **تولید زیرنویس فارسی** را فعال کنید.
- **زیرنویس آماده** — با **ترجمهٔ SRT** یک یا چند فایل انگلیسی را بدون نیاز به ویدیو انتخاب کنید.
- برای ترجمهٔ آزمایشی فارسی، مدل [MiLMMT 4B Q6_K](https://huggingface.co/mradermacher/MiLMMT-46-4B-v1.0-GGUF) را یک‌بار دانلود کنید (۲٫۹۷ گیبی‌بایت). **شروع پردازش** را بزنید. ترجمه کنار فایل اصلی ذخیره می‌شود، مثلاً `film.milmmt.auto.fa.srt`.

حالت پیش‌فرض **خودکار** ابتدا CUDA را امتحان می‌کند و اگر راه‌اندازی نشود، متناسب با پردازنده ۱ تا ۶ رشته انتخاب می‌کند. می‌توانید ۲، ۶ یا ۸ رشته یا مقدار دلخواه در تنظیمات را هم انتخاب کنید. برای شتاب‌دهی با کارت NVIDIA به درایور سازگار و کتابخانه‌های CUDA Runtime و cuBLAS نسخهٔ ۱۲٫۸ نیاز دارید. برای بسته‌های EXE و DEB این کتابخانه‌ها را جداگانه نصب کنید.

از بالای پنجره زبان رابط را تغییر دهید. در تنظیمات می‌توانید خروجی VTT و TXT بگیرید، واژه‌ها را اصلاح کنید یا یک نسخهٔ جدا از ویدیو با زیرنویس قابل انتخاب بسازید. فایل اصلی دست‌نخورده می‌ماند.

## ساخت از سورس

ساخت ابزار ترجمه به CMake 3.22 یا جدیدتر و کامپایلر C++17 نیاز دارد.

نسخهٔ ۲۲٫۱۲ یا جدیدتر Node.js، نسخهٔ پایدار Rust و [پیش‌نیازهای Tauri 2](https://v2.tauri.app/start/prerequisites/) را نصب کنید. در اوبونتو FFmpeg را نصب کنید و در ویندوز اسکریپت `./scripts/windows-media.ps1` را در PowerShell اجرا کنید.

```sh
npm ci
npm run tauri -- build
```

[ساخت و آزمون بسته‌ها](.github/workflows/installers.yml) · [مجوز وابستگی‌ها](src-tauri/NOTICES.txt)

برای ساخت موتور CUDA، پوشهٔ `src-tauri/milmmt` را با CUDA Toolkit و گزینهٔ `-DGGML_CUDA=ON` در مسیر ساخت جداگانه کامپایل کنید. نمونهٔ دستور در [روند ساخت](.github/workflows/installers.yml) آمده است.
