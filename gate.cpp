#include "gate.hpp"

#include "msl/2d_util.hpp"
#include "msl/glut_input.hpp"

msl::sprite gate_t::spr_m;

gate_particle_t::gate_particle_t(const vec2& pos):pos(pos)
{
	float color=(rand()%1000)/1000.0;
	col.r=color-0.2;
	col.g=color+0.2;
	col.b=0;
	col.a=(300+rand()%250)/1000.0;
}

void gate_particle_t::loop(const double dt)
{
	col.a-=decay_rate*dt;
	rad-=decay_rate*dt;

	if(col.a<=0||rad<=0)
		dead=true;

	pos+=vec2(cos(dir),sin(dir))*speed*dt;
}

void gate_particle_t::draw(const vec2& camera)
{
	vec2 draw_pos=-camera+pos;
	msl::draw_circle(draw_pos.x,draw_pos.y,rad,col);
}

gate_t::gate_t(const vec2& pos,const double dir):scene_t(pos,dir)
{}

void gate_t::setup()
{
	spr_m.open("images/m_gate.png",3);
}

void gate_t::loop(const double dt)
{
	if(active)
	{
		if(spread_val<spread)
			spread_val+=spread*dt;
		else
			can_jump=true;

		particle_timer-=dt;

		if(particle_timer<=0)
		{
			for(int ii=0;ii<20;++ii)
				particles.push_back({pos+vec2(rand()%(int)spread_val-rand()%(int)spread_val,
					rand()%(int)spread_val-rand()%(int)spread_val)});
			particle_timer=partice_delay;
		}

		active_timer-=dt;

		if(active_timer<=0)
			active=false;
	}
	else
	{
		can_jump=false;
		spread_val=1;
	}

	if(!can_jump)
		active_timer=active_delay;

	for(auto& ii:particles)
		ii.loop(dt);

	for(size_t ii=0;ii<particles.size();++ii)
	{
		if(particles[ii].dead)
		{
			particles.erase(particles.begin()+ii);
			--ii;
		}
	}

	if(msl::input_check_pressed(kb_space))
		active=!active;
}

void gate_t::draw(const vec2& camera)
{
	if(drawable(camera))
	{
		double dis=spread*2;
		vec2 draw_pos=-camera+pos;

		size_t image=0;

		if(active)
			image=1;
		if(can_jump)
			image=2;

		draw_pos+=vec2(cos(dir+M_PI),sin(dir+M_PI))*dis;
		spr_m.draw(draw_pos.x,draw_pos.y,dir*180.0/M_PI,image,1);

		draw_pos-=vec2(cos(dir+M_PI),sin(dir+M_PI))*dis;
		draw_pos+=vec2(cos(dir),sin(dir))*dis;
		spr_m.draw(draw_pos.x,draw_pos.y,dir*180.0/M_PI,image,-1);

		for(auto& ii:particles)
			ii.draw(camera);
	}
}