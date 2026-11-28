#include "jumpable.hpp"

jumpable_t::jumpable_t(const vec2& pos,const double dir):scene_t(pos,dir)
{}

void jumpable_t::update_jumpable(const double dt,const std::vector<gate_t*>& gates)
{
	if(can_jump)
	{
		for(auto& gate:gates)
		{
			if(gate!=nullptr&&gate->can_jump&&gate->mate!=nullptr&&gate->mate->can_jump&&
				msl::point_distance(pos.x,pos.y,gate->pos.x,gate->pos.y)<gate->spread)
			{
				can_jump=false;
				jump_rad=gate->mate->spread*1.75;
				jump_timer=gate->mate->active_timer;
				jump_pos=gate->mate->pos;
				pos=gate->mate->pos+pos-gate->pos;
				break;
			}
		}
	}
	else
	{
		jump_timer-=dt;

		if(jump_timer<=0||msl::point_distance(pos.x,pos.y,jump_pos.x,jump_pos.y)>jump_rad)
			can_jump=true;
	}
}