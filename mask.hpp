#ifndef MASK_HPP
#define MASK_HPP

#include "msl/2d_util.hpp"
#include "scene.hpp"
#include "vec2.hpp"

#include <utility>
#include <vector>

class mask_t:public scene_t
{
	public:
		static bool collision(const mask_t& lhs,const mask_t& rhs);

		mask_t(const vec2& pos={0,0},const double dir=0);

		void draw(const vec2& camera,const msl::color& col={0,1,0,0.5});

		void loop();

		std::vector<std::pair<vec2,double>> circles_local;
		std::vector<std::pair<vec2,double>> circles;

		double bounding_rad=0;
};

#endif