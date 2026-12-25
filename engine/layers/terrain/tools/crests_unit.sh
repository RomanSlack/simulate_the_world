#!/bin/sh
# The generator's own tests, seconds.
cd "$(dirname "$0")"
nice -n 15 rustc --edition 2024 -O --test ../src/landforms/crests.rs -o /root/l6/form-crests/unit && /root/l6/form-crests/unit --nocapture 2>&1 | grep -E "FAILED|panicked|test result|slope|outside"
