#ifndef STARFIELD_HPP
#define STARFIELD_HPP

#include "msl/sprite.hpp"
#include "vec2.hpp"

class starfield_t
{
	public:
		static void setup();
		void loop(const double dt);
		void draw_bottom(const vec2& camera);
		void draw_top(const vec2& camera);

	private:
		void draw_layer(const vec2& camera,const msl::sprite& spr,const vec2& offset,const bool shimmer);

		static msl::sprite bottom_spr;
		static msl::sprite top_spr;

		vec2 bottom_offset={0,0};
		vec2 bottom_speed={1,-2};
		vec2 top_offset={0,0};
		vec2 top_speed={-2,2};

		float shimmer_val=0;
		bool shimmer_dir=false;
		float shimmer_dev=0.1;
		float shimmer_rate=1;
};

#endif