// Stands in for ecology.slang in the CPU build: one thicket community everywhere (forms row 0).
static const uint ECO_W_WATER = 1022u;
uint eco_stored_state(uint level, uint face, uint i, uint j) { return 255u << 20u; }
uint eco_interp(uint4 corners, uint4 weights) { return corners.x; }
