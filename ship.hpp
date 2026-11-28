#ifndef SHIP_HPP
#define SHIP_HPP

#include "gate.hpp"
#include "jumpable.hpp"
#include "mask.hpp"
#include "msl/sprite.hpp"

class ship_t:public jumpable_t
{
	public:
		ship_t(const vec2& pos={0,0},const double dir=0);

		static void setup();

		void loop(const double dt,const std::vector<gate_t*>& gates={},const std::vector<ship_t*>& ships={});

		void draw(const vec2& camera);

		static msl::sprite spr_m_shuttle;
		static msl::sprite spr_m_cargo;
		static msl::sprite spr_m_satelite;
		static msl::sprite spr_m_station;

		static mask_t mask_m_shuttle;
		static mask_t mask_m_cargo;
		static mask_t mask_m_satelite;
		static mask_t mask_m_station;

		bool controlled=false;
		vec2 mov={0,0};

		double speed=8;
		double max_speed=10;

		double rot=M_PI;

		int spr=0;
		msl::color color={0,1,0,0.5};

		mask_t mask;
};

#endif