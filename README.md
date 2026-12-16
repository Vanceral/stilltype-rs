# Stilltype

Stilltype is a native Linux app for reading books through typing practice. Your library and reading progress stay on your computer.

    sudo dnf install cargo gcc libxkbcommon-devel poppler-utils pulseaudio-utils curl
    cargo run --release     # run
    ./build-appimage.sh     # package, with the speech engine bundled

Voices: press Esc, then choose **Download voices…**. Voices are downloaded from the Piper Voices project on Hugging Face. Without the AppImage, the first voice also downloads the speech engine. Dictionaries: press Esc, then choose **Dictionaries…**.

Stilltype is licensed under **GNU GPL version 3 or any later version**; see [LICENSE](LICENSE). Bundled fonts have separate SIL Open Font License notices in `fonts/`. The AppImage build downloads Piper and espeak-ng; voice models have individual licenses. Check those upstream terms before redistributing bundled builds or voices.
