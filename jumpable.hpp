#ifndef JUMPABLE_HPP
#define JUMPABLE_HPP

#include "gate.hpp"
#include "scene.hpp"

#include <vector>

class jumpable_t:public scene_t
{
	public:
		jumpable_t(const vec2& pos={0,0},const double dir=0);

		void update_jumpable(const double dt,const std::vector<gate_t*>& gates);

		bool can_jump=false;
		double jump_rad=0;
		double jump_timer=0;
		vec2 jump_pos={0,0};
};

#endif