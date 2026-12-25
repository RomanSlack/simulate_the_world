// Generated from src/formation_table.rs (ADR 0253): do not edit.
// Brightness of a rock formation over the mean of its lithology class, by the low 7 bits of
// geology.rock's code: class | formation << 4.
static const float FORMATION_TONE[72] = {
    1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, // class 0
    1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, // class 1
    1.000, 1.070, 0.886, 1.064, 0.953, 0.922, 0.849, 0.884, // class 2
    1.000, 1.219, 1.010, 1.098, 1.000, 0.813, 1.024, 1.000, // class 3
    1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, // class 4
    1.000, 0.999, 1.020, 1.000, 1.000, 1.000, 1.000, 1.000, // class 5
    1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, // class 6
    1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, // class 7
    1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000, // class 8
};

float formation_tone(uint code)
{
    return FORMATION_TONE[min(code & 15u, 8u) * 8u + ((code >> 4u) & 7u)];
}
