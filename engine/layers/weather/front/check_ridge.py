"""Count sharp changes inside the fixed mountain in ridge.txt, 1080p CRF 12."""
import argparse
import json

import cv2


def measure(video):
    cap = cv2.VideoCapture(video)
    if not cap.isOpened() or abs(cap.get(cv2.CAP_PROP_FPS) - 30) > 0.01:
        raise ValueError("Expected a 30 fps recording")
    changes = []
    previous = None
    count = 0
    while True:
        ok, frame = cap.read()
        if not ok:
            break
        if frame.shape[:2] != (1080, 1920):
            raise ValueError("Expected 1920x1080")
        ridge = cv2.cvtColor(frame[390:465, 675:1375], cv2.COLOR_BGR2GRAY)
        if count >= 30:
            changes.append(cv2.countNonZero(cv2.inRange(cv2.absdiff(ridge, previous), 9, 255)))
        previous = ridge
        count += 1
    cap.release()
    if count != 120:
        raise ValueError(f"Expected 120 frames, found {count}")
    return dict(peak_px=max(changes), peak_frame=30 + changes.index(max(changes)),
                total_pixel_frames=sum(changes), flashes=sum(x > 300 for x in changes))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("video")
    cv2.setNumThreads(2)
    result = measure(parser.parse_args().video)
    print(json.dumps(result))
    raise SystemExit(int(result["flashes"] > 0))
