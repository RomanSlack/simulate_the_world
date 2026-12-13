"""Measure motion in fixed 50 Hz, 1920x1080 clips from running-water-0012.md.

Usage: python flow_motion.py --camera 5 path/to/before.mp4 path/to/after.mp4
Luma acceleration flags whole-frame pops. Sparse tracks verify that the
dominant motion in the two upstream views is towards the camera.
"""
import argparse
import json

import cv2 as cv
import numpy as np


CROP = {1: (.20, .36, .80, .89), 5: (.427, .243, .566, .862), 12: (.392, .438, .648, .901)}


def tracks(previous, image, camera):
    # Restrict the waterfall to the central sheet. Discard stationary points
    # and any tracks that fail a forward and backward consistency check.
    h, w = image.shape
    if camera == 5:
        points = np.mgrid[int(.29*h):int(.70*h):9, int(.485*w):int(.53*w):9]
    else:
        points = np.mgrid[int(.43*h):int(.85*h):10, int(.28*w):int(.74*w):10]
    points = points[::-1].reshape(2, -1).T.astype('f').copy()
    options = dict(winSize=(15, 15), maxLevel=3)
    moved, ok, _ = cv.calcOpticalFlowPyrLK(previous, image, points, None, **options)
    back, ok2, _ = cv.calcOpticalFlowPyrLK(image, previous, moved, None, **options)
    delta = moved - points
    keep = (ok[:, 0] > 0) & (ok2[:, 0] > 0)
    keep &= np.linalg.norm(back - points, axis=1) < 1
    keep &= np.linalg.norm(delta, axis=1) > .65
    return delta[keep]


def measure(path, camera):
    capture = cv.VideoCapture(path)
    if not capture.isOpened() or capture.get(cv.CAP_PROP_FPS) != 50:
        raise ValueError(f'Expected a 50 Hz recording at {path}')
    left, top, right, bottom = CROP[camera]
    flow, acceleration, frames = [], [], []
    for index in range(1, int(capture.get(cv.CAP_PROP_FRAME_COUNT)) + 1):
        ok, frame = capture.read()
        if not ok or frame.shape[:2] != (1080, 1920):
            raise ValueError(f'Invalid frame {index} in {path}')
        if index < 32:
            continue
        image = cv.cvtColor(frame, cv.COLOR_BGR2GRAY)
        h, w = image.shape
        frames.append(image[int(top*h):int(bottom*h), int(left*w):int(right*w)].astype('f'))
        if len(frames) == 3:
            acceleration.append(np.abs(frames[1] - .5 * (frames[0] + frames[2])).mean())
            del frames[0]
        if camera != 12 and index >= 49 and index % 8 == 1:
            flow.extend(tracks(previous, image, camera))
        previous = image
    capture.release()
    d2 = np.array(acceleration)
    result = dict(clip=path, d2=float(d2.mean()), peak_over_median=float(d2.max() / np.median(d2)))
    if flow:
        displacement = np.asarray(flow)[:, 1]
        result.update(tracked=len(flow), dy_px=float(np.median(displacement)),
                      fraction_down=float(np.mean(displacement > 0)))
    print(json.dumps(result), flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--camera', type=int, required=True, choices=CROP)
    parser.add_argument('clips', nargs='+')
    args = parser.parse_args()
    cv.setNumThreads(2)
    for clip in args.clips:
        measure(clip, args.camera)
