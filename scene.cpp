#include "scene.hpp"

#include "msl/2d.hpp"

scene_t::scene_t(const vec2& pos,const double dir):pos(pos),dir(dir)
{}

bool scene_t::drawable(const vec2& camera) const
{
	vec2 draw_pos=-camera+pos;

	return (draw_pos.x>=-msl::window_width&&draw_pos.x<=msl::window_width&&
		draw_pos.y>=-msl::window_height&&draw_pos.y<=msl::window_height);
}