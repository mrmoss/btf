#include "mask.hpp"

#include <cmath>

bool mask_t::collision(const mask_t& lhs,const mask_t& rhs)
{
	auto distance=msl::point_distance(lhs.pos.x,lhs.pos.y,rhs.pos.x,rhs.pos.y);

	if(distance<=lhs.bounding_rad+rhs.bounding_rad)
		for(auto& ll:lhs.circles)
			for(auto& rr:rhs.circles)
				if(msl::point_distance(ll.first.x,ll.first.y,rr.first.x,rr.first.y)<=ll.second+rr.second)
					return true;

	return false;
}

mask_t::mask_t(const vec2& pos,const double dir):scene_t(pos,dir)
{}

void mask_t::loop()
{
	circles.clear();
	bounding_rad=0;

	for(auto& circle:circles_local)
	{
		auto tempx=vec2(cos(dir),sin(dir))*circle.first.x;
		auto tempy=vec2(cos(dir+M_PI/2.0),sin(dir+M_PI/2.0))*circle.first.y;
		auto temp=tempx+tempy;
		circles.push_back({pos+temp,circle.second});

		bounding_rad=std::max(bounding_rad,msl::point_distance(0,0,temp.x,temp.y)+circle.second);
	}
}

void mask_t::draw(const vec2& camera,const msl::color& col)
{
	vec2 draw_pos=-camera;

	//msl::draw_circle((draw_pos+pos).x,(draw_pos+pos).y,bounding_rad,col);

	for(auto& circle:circles)
	{
		vec2 temp=draw_pos+circle.first;
		msl::draw_circle(temp.x,temp.y,circle.second,col);
	}
}