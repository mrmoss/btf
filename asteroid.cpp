#include "asteroid.hpp"

msl::sprite asteroid_t::spr_small;
msl::sprite asteroid_t::spr_medium;
msl::sprite asteroid_t::spr_large;

asteroid_t::asteroid_t(const vec2& pos,const double dir):jumpable_t(pos,dir)
{
	this->dir=rand()%360*M_PI/180;
}

void asteroid_t::setup()
{
	spr_small.open("images/asteroid_small.png");
	spr_medium.open("images/asteroid_medium.png");
	spr_large.open("images/asteroid_large.png");
}

void asteroid_t::loop(const double dt,const std::vector<gate_t*>& gates)
{
	pos+=vec2(cos(dir),sin(dir))*speed*dt;
	face_dir+=rot*dt;

	update_jumpable(dt,gates);
}

void asteroid_t::draw(const vec2& camera)
{
	if(drawable(camera))
	{
		vec2 draw_pos=-camera+pos;

		if(size==0)
			spr_small.draw(draw_pos.x,draw_pos.y,face_dir*180/M_PI);
		else if(size==1)
			spr_medium.draw(draw_pos.x,draw_pos.y,face_dir*180/M_PI);
		else
			spr_large.draw(draw_pos.x,draw_pos.y,face_dir*180/M_PI);
	}
}