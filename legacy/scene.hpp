#ifndef SCENE_HPP
#define SCENE_HPP

#include "vec2.hpp"

#include <cmath>

class scene_t
{
	public:
		scene_t(const vec2& pos={0,0},const double dir=0);

		bool drawable(const vec2& camera) const;

		vec2 pos;
		double dir;
};

#endif