#ifndef GATE_HPP
#define GATE_HPP

#include "scene.hpp"
#include "msl/sprite.hpp"

#include <cmath>
#include <cstdlib>
#include <ctime>
#include <vector>

class gate_particle_t
{
	public:
		gate_particle_t(const vec2& pos={0,0});

		void loop(const double dt);
		void draw(const vec2& camera);

		vec2 pos;
		double speed=4+rand()%20;
		double dir=rand()%360*M_PI/180;

		msl::color col;
		double rad=4+rand()%4;

		double decay_rate=(1000+rand()%1000)/2000.0;
		bool dead=false;
};

class gate_t:public scene_t
{
	public:
		gate_t(const vec2& pos={0,0},const double dir=0);

		static void setup();

		void loop(const double dt);
		void draw(const vec2& camera);

		static msl::sprite spr_m;

		double spread_val=1;
		double spread=40;

		float particle_timer=0;
		float partice_delay=1.0/100;

		bool active=false;
		double active_timer=0;
		double active_delay=3;

		bool can_jump=false;

		std::vector<gate_particle_t> particles;

		gate_t* mate=nullptr;
};

#endif