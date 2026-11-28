#ifndef ASTEROID_HPP
#define ASTEROID_HPP

#include "jumpable.hpp"
#include "msl/sprite.hpp"

class asteroid_t:public jumpable_t
{
	public:
		asteroid_t(const vec2& pos={0,0},const double dir=0);

		static void setup();

		void loop(const double dt,const std::vector<gate_t*>& gates);

		void draw(const vec2& camera);

		static msl::sprite spr_small;
		static msl::sprite spr_medium;
		static msl::sprite spr_large;

		double rot=(1+rand()%100)/100.0*M_PI;
		double speed=10+rand()%30;
		double face_dir=rand()%360*M_PI/180;
		size_t size=rand()%3;
};

#endif