.PHONY: build check icon package release-preflight lint perf latency linux-build linux-check linux-package linux-latency
build:
	bash scripts/build-app.sh
check:
	STIRRO_RUN_GUI_CHECKS=1 bash scripts/check.sh
icon:
	swift scripts/render-icon.swift Resources/AppIcon.png
package:
	python3 scripts/release.py --mode local
release-preflight:
	python3 scripts/release.py --mode tagged --preflight-only

lint:
	bash scripts/lint-workflows.sh

perf:
	python3 scripts/perf.py

latency:
	bash scripts/latency.sh

linux-build:
	cd linux && cargo build --release --locked
linux-check:
	bash scripts/check-linux.sh
linux-package:
	python3 scripts/package-linux.py
linux-latency:
	bash scripts/latency-linux.sh
