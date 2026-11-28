#include "starfield.hpp"

#include <cmath>

msl::sprite starfield_t::bottom_spr;
msl::sprite starfield_t::top_spr;

void starfield_t::setup()
{
	bottom_spr.open("images/starfield_bottom.png");
	top_spr.open("images/starfield_top.png");
}

void starfield_t::loop(const double dt)
{
	bottom_offset+=bottom_speed*dt;

	if(bottom_offset.x>=(int)bottom_spr.width()||bottom_offset.x<=-(int)bottom_spr.width())
		bottom_offset.x=0;
	if(bottom_offset.y>=(int)bottom_spr.height()||bottom_offset.y<=-(int)bottom_spr.height())
		bottom_offset.y=0;

	top_offset+=top_speed*dt;

	if(top_offset.x>=(int)top_spr.width()||top_offset.x<=-(int)top_spr.width())
		top_offset.x=0;
	if(top_offset.y>=(int)top_spr.height()||top_offset.y<=-(int)top_spr.height())
		top_offset.y=0;

	if(!shimmer_dir)
		shimmer_val-=shimmer_rate*dt;
	else
		shimmer_val+=shimmer_rate*dt;

	if(fabs(shimmer_val)>=shimmer_dev)
		shimmer_dir=!shimmer_dir;
}

void starfield_t::draw_bottom(const vec2& camera)
{
	draw_layer(camera,top_spr,top_offset,true);
}

void starfield_t::draw_top(const vec2& camera)
{
	//draw_layer(camera,top_spr,top_offset,true);
}

void starfield_t::draw_layer(const vec2& camera,const msl::sprite& spr,const vec2& offset,const bool shimmer)
{
	vec2 dim{(double)spr.width(),(double)spr.height()};

	double camx=camera.x/dim.x;
	double camy=camera.y/dim.y;

	camx-=(int)camx;
	camy-=(int)camy;

	camx*=dim.x;
	camy*=dim.y;

	if(camx>=0)
		camx-=dim.x;
	if(camy>=0)
		camy-=dim.y;

	for(int xx=-3;xx<3;++xx)
	{
		for(int yy=-3;yy<3;++yy)
		{
			double draw_x=-camx+xx*dim.x+offset.x;
			double draw_y=-camy+yy*dim.y+offset.y;
			float alpha=1-shimmer_dev;

			if(shimmer)
				alpha-=shimmer_val;

			spr.draw(draw_x,draw_y,0,0,1,1,{1,1,1,alpha});
		}
	}
}