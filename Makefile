.PHONY: run release frontend icons

frontend:
	cd frontend && pnpm build

run: frontend
	cargo run --locked

release: frontend
	cargo build --release --locked

icons:
	rsvg-convert --width 512 --height 512 frontend/public/mark.svg --output backend/resources/icon.png
	magick backend/resources/icon.png -resize 128x128 -depth 8 rgba:backend/resources/icon.rgba
	magick backend/resources/icon.png -define icon:auto-resize=256,128,64,48,40,32,24,20,16 backend/resources/icon.ico
