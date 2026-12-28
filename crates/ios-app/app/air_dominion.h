// C interface of the game; crates/ios-app/src/lib.rs implements it.
#pragma once
#include <stdbool.h>
#include <stdint.h>

typedef struct Game Game;
typedef struct Sound Sound;

Game *game_open(void *layer, uint32_t width, uint32_t height, float left, float right, float sample_rate);
void game_resize(Game *game, uint32_t width, uint32_t height, float left, float right);
void game_safe_edges(Game *game, float top, float bottom);
void game_touch(Game *game, uint64_t id, int32_t phase, float x, float y);
void game_pause(Game *game);
void game_start(Game *game, bool from_runway);
int32_t game_tick(Game *game, double dt);
const char *game_failure(const Game *game);
Sound *game_sound_open(const Game *game);
void game_sound(Sound *sound, float *left, float *right, uint32_t frames);
